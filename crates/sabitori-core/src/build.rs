//! Converts an [`Element`] tree into layout (via Taffy) and a flat
//! [`RenderList`] of draw commands.
//!
//! # Usage
//!
//! ```ignore
//! let root = div().w_full().h_full().bg(Color::BLACK).children([
//!     text("Hello").font_size(24.0),
//! ]);
//!
//! let result = build_tree(&root, 800.0, 600.0);
//! // result.render_list  — feed to GPU renderer
//! // result.hit_regions  — feed to input system
//! ```

use crate::element::{
    AlignContent, AlignItems, AlignSelf, Anchor, Cursor, Dimension, Display, Element, ElementKind,
    ElementStyle, FlexDirection, FlexWrap, GridAutoFlow, GridPlacement, JustifyContent, Overflow,
    Placement, Position, Track, TrackSize, Typography,
};
use crate::Corners;
use crate::render_list::{GroupDraw, GooDraw, PathFillDraw, ImageDraw, PolylineDraw, RectDraw, RenderCommand, RenderList, RingDraw, TextDraw};
use crate::{Color, GradientKind, Grain, Point, Rect};

use crate::TextMetrics;

use taffy::{
    AvailableSpace, LengthPercentage, LengthPercentageAuto,
    Size as TaffySize, Style as TaffyStyle, TaffyTree,
};
// 0.14 から `AUTO` / `MIN_CONTENT` / `MAX_CONTENT` はトレイト越しの定数に
// なったので、名前で書くには持ち込みが要る。
use taffy::style_helpers::{TaffyAuto, TaffyMaxContent, TaffyMinContent};

// ---------------------------------------------------------------------------
// Hit region for event dispatch
// ---------------------------------------------------------------------------

/// A clickable/hoverable region produced during the build step.
#[derive(Debug)]
pub struct HitRegion {
    /// Absolute bounding box.
    pub rect: Rect,
    /// Depth-first index in **paint order**. `z_index` を書いた兄弟が居ると
    /// 元のツリー順とはずれる (奥から順に番号が振られる)。
    pub element_index: usize,
    /// Element ID (if set via `.id("name")`).
    pub id: Option<String>,
    /// Whether this region has a click handler.
    pub clickable: bool,
    /// [`Element::click`] で処理を結んである (= 押すと動く)。
    /// `clickable` は id-bearing でも true になってしまうので、 「本物の click
    /// 対象 vs id 付きの単なる selectable な領域」 を区別するためのフラグ。
    /// 指で選んだ範囲のつまみと重なったときに、 どちらを優先するかの判定で使う。
    pub has_click_handler: bool,
    /// Whether this region has a hover handler or hover_style.
    pub hoverable: bool,
    /// Whether this region can receive focus.
    pub focusable: bool,
    /// 無効な要素 (`.disabled(true)`) か、その子孫。ポインタは**吸う**が、
    /// click も focus も起きない (#62)。`is_interactive` は true のまま —
    /// 下の要素へ抜けさせないための吸収そのものが役目なので。
    pub disabled: bool,
    /// Tooltip text (if set via `.tooltip("...")`).
    pub tooltip: Option<String>,
    /// Drag payload data (if set via `.draggable("...")`).
    pub drag_data: Option<String>,
    /// Whether this region is a drop zone (set via `.droppable()`).
    pub drop_zone: bool,
    /// 窓のつかみどころ (`.window_drag()`)。ここが押下の最前面なら、ランタイムは
    /// クリックの代わりに窓のドラッグ (ダブルクリックなら拡大) を始める。
    pub window_drag: bool,
    /// 押すと窓そのものを操作する (`.window_action(..)`)。ランタイムはこの領域の
    /// クリックで窓に掛ける (クリック自体も今まで通りアプリへ届く)。無効なら `None`。
    pub window_action: Option<crate::element::WindowAction>,
    /// 右クリックを下へ通す (`.right_click_through()`)。ランタイムは右クリックの
    /// 宛先を探すときこの領域を飛ばす (左クリックとホバーは受ける)。
    pub right_click_through: bool,
    /// Cursor preference (set via `.cursor(...)`). `None` means
    /// "no opinion" — runtime falls back to platform default.
    pub cursor: Option<Cursor>,
    /// 支援技術に伝える役割 (`.role(..)`)。 `None` は意味を持たない入れ物。
    pub role: Option<crate::element::Role>,
    /// 支援技術が読み上げる名前 (`.label(..)`)。 アイコンだけのボタンや画像など、
    /// 見た目から名前が取れないものに付く。
    pub label: Option<String>,
    /// 見出しの階層 (`.heading(n)`)。 `role` が `Heading` のときだけ意味がある。
    pub heading_level: Option<u8>,
    /// **手前の層に居るか** — `.overlay()` の子孫か、`overlay_view` が返した木。
    ///
    /// 「幕が下りている間は下に触らせない」を判定するのに要る。かつては
    /// `element_index >= OVERLAY_INDEX_BASE` で代用していたが、あの帯が付くのは
    /// **`overlay_view` (外付け) だけ**で、`.overlay()` (内側) は普通の連番のまま
    /// 素通りしていた。組み込みの menu / modal / dropdown / toast は全部内側なので、
    /// 代用では**どれ 1 つ止まらなかった**。
    pub overlay: bool,
    /// 描かれた層 ([`Element::layer`])。押す判定は手前の層が先。
    pub layer: u8,
}

impl HitRegion {
    /// この領域がポインタ入力を**受け取れる**か。
    ///
    /// `false` を返すのは、 `.role()` / `.label()` だけを持つ「意味のためだけ」の
    /// 領域。 表のセル、 見出し、 画像の alt など、 押す先ではないもの。
    ///
    /// # なぜこの区別が要るか
    ///
    /// issue #21 で、 役割やラベルを持つ要素も `hit_regions` に出すようにした
    /// (支援技術に渡すには意味を持つものが全部並んでいる必要がある)。 ところが
    /// 押下解決は「点を含む最前面の領域」で打ち切っていたので、 **意味だけの子が
    /// 手前に居ると、 id を持つ親のクリックが死ぬ**ようになっていた。
    ///
    /// 実際 0.4.0 の `table` で踏んだ: セルに `Role::Cell` を付けた瞬間、
    /// 行のクリックが一切通らなくなった。 「役割を書き足しただけで動かなくなる」
    /// のは最悪の壊れ方なので、 ポインタを解決する側が意味だけの領域を
    /// 透過するようにした。
    pub fn is_interactive(&self) -> bool {
        self.clickable || self.focusable || self.hoverable || self.drop_zone
            || self.drag_data.is_some() || self.window_drag
    }
}

// ---------------------------------------------------------------------------
// Build result
// ---------------------------------------------------------------------------

/// Measured scroll container info from layout.
#[derive(Debug, Clone)]
pub struct ScrollMeasure {
    /// Total content width (furthest-right child edge).
    pub content_width: f32,
    /// Total content height (furthest-down child edge).
    pub content_height: f32,
    /// Viewport width (the scroll container's own width).
    pub viewport_width: f32,
    /// Viewport height (the scroll container's own height).
    pub viewport_height: f32,
    /// 画面座標の矩形。**掴める帯はここから組む** ── `hit_regions` を id で
    /// 引き直すと、当たり領域を持たない面（意味だけの面）で取りこぼす。
    pub rect: Rect,
    /// `.scrollbar_grab(幅)` の幅。`None` なら印だけ（掴めない）。
    pub grab: Option<f32>,
    /// この面と、その中の要素の番号 ([`HitRegion::element_index`])。帯の上にある物が
    /// 面の中身か、手前に重なった別の物かを見分けるのに使う。
    pub elements: std::ops::Range<usize>,
}

/// **親の箱からはみ出した子** ([#95](https://github.com/Mutafika/sabitori/issues/95))。
///
/// 窓を縮めたときの崩れ (横一列の子が縮まずに重なる、表の列が切れる) は、
/// 描画もレイアウトも正常に終わるので何も出ない。レイアウトの結果から
/// 「子の箱が親の箱 (padding の内側まで) を越えた」所を拾って知らせる。
///
/// 対象外 (わざとはみ出させる所):
/// - `.scroll(..)` / `.overflow_hidden()` の直接の子 (切り取る・流すのが仕事)
/// - `.absolute()` / [`Element::anchor_to`](crate::element::Element::anchor_to) /
///   `.overlay()` で浮かせた要素
/// - [`Element::allow_overflow`](crate::element::Element::allow_overflow) を付けた要素
/// - 見た目だけの移動 (`translate` / `scale`)。比べるのはレイアウトが置いた位置
///
/// 根の要素は**窓**を親として見る (窓より広い画面は右端が切れる)。
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutOverflow {
    /// はみ出した要素の id。
    pub id: Option<String>,
    /// 根からの経路。id があれば `#id`、無ければ `種類[兄弟の中の番号]`。
    /// 例: `#app > div[1] > #toolbar > text[3]("期間")`。
    pub path: String,
    /// はみ出した要素の箱 (画面座標。見た目だけの `translate` / `scale` は含まない)。
    ///
    /// レイアウトの**丸める前**の値 (描かれる箱とは 1px 未満ずれうる)。丸めた後で
    /// 比べると、丸めの 1px をはみ出しと数えてしまう (#104)。
    pub rect: Rect,
    /// 親の箱 (padding を含む・画面座標)。根なら窓。
    pub parent: Rect,
    /// 各辺で親を越えた量 (px)。越えていない辺は 0。
    pub by: crate::Edges<f32>,
    /// 祖先の切る入れ物 (`.scroll(..)` / `.overflow_hidden()`) が見せている範囲。
    /// `None` = 切られていない。目印はこの中にだけ描く — スクロールで隠れた行の
    /// はみ出しが、ヘッダやツールバーの上に出ないように。
    pub clip: Option<Rect>,
}

/// 後ろをぼかす箱 ([`Element::backdrop_blur`])。ぼかすのは OS なので、描画命令
/// とは別に [`BuildResult::backdrops`] で窓側へ渡す。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackdropRegion {
    /// 箱 (画面座標。見た目の `translate` / `scale` を含む)。
    pub rect: Rect,
    /// 角の丸み (`scale` を掛け、箱に収めた後)。
    pub corner_radii: Corners<f32>,
    /// 祖先から畳んだ不透明度。
    pub opacity: f32,
    pub material: crate::element::BackdropBlur,
    /// 祖先の切る入れ物が見せている範囲。`None` = 切られていない。
    pub clip: Option<Rect>,
}

/// The result of [`build_tree`].
pub struct BuildResult {
    /// Flat list of draw commands (rects + text) in painter order (back to front).
    pub render_list: RenderList,
    /// Overlay draw commands — rendered after all base content (rects + text).
    pub overlay_list: RenderList,
    /// `render_list` (層 0) と `overlay_list` の間に描く層 ([`Element::layer`] が 1 以上)。番号の小さい順。
    /// 各層は、前の層を描き終えてから描く。
    pub layer_lists: Vec<(u8, RenderList)>,
    /// Hit-testable regions (front to back order for picking).
    pub hit_regions: Vec<HitRegion>,
    /// Measured scroll containers: id → (content_height, viewport_height).
    pub scroll_measures: std::collections::HashMap<String, ScrollMeasure>,
    /// Absolute Y of the elements named in the caller's probe set — reported
    /// **even when the element is scrolled out of view**.
    ///
    /// `hit_regions` only carries what is visible (an element fully outside its
    /// parent clip is dropped), so "where is element X" is unanswerable for
    /// off-screen content — which is exactly what scroll-to-element needs.
    /// Layout knows the position regardless; this map just surfaces it.
    /// Empty unless [`build_tree_probed`] / [`build_tree_measured_probed`] was used.
    pub probe_positions: std::collections::HashMap<String, f32>,
    /// 親からはみ出した子。見つけた順 (根に近い方から)。[`LayoutOverflow`] を参照。
    pub overflows: Vec<LayoutOverflow>,
    /// 後ろをぼかす箱。描いた順 (奥から)。[`BackdropRegion`] を参照。
    pub backdrops: Vec<BackdropRegion>,
}

impl BuildResult {
    /// 全部の層の描画命令を、描く順に (層 0 → `layer_lists` → 上掛け)。
    pub fn all_commands(&self) -> impl Iterator<Item = &crate::render_list::RenderCommand> {
        self.render_list
            .commands
            .iter()
            .chain(self.layer_lists.iter().flat_map(|(_, l)| l.commands.iter()))
            .chain(self.overlay_list.commands.iter())
    }

    /// 層 1 以上を層 0 の後ろに寄せる。N 層を描かない経路 (3D シーン・画面外・別窓) 用:
    /// 中身は消えず、重なりの順 (下の文字が透ける) だけが従来どおりになる。
    pub fn flatten_layers(&mut self) {
        for (_, l) in std::mem::take(&mut self.layer_lists) {
            self.render_list.commands.extend(l.commands);
        }
    }

    /// 掴める帯 ── `.scrollbar_grab(幅)` を書いた面のうち、**いま中身が
    /// 溢れている**物だけ。
    ///
    /// 掴みはランタイムが受けるので、位置も寸法もここから読む。計り直さず
    /// 走査の控え（`scroll_measures`）から組むのは、**描いた物と同じ数字**で
    /// なければ掴んだ所と摘まんだ物が食い違うから（`crate::scrollbar`）。
    pub fn scroll_bars(&self) -> Vec<crate::scrollbar::ScrollBar> {
        let mut out: Vec<crate::scrollbar::ScrollBar> = self
            .scroll_measures
            .iter()
            .filter(|(_, m)| m.content_height > m.viewport_height + 1.0)
            .filter_map(|(id, m)| {
                Some(crate::scrollbar::ScrollBar {
                    id: id.clone(),
                    rect: m.rect,
                    content: m.content_height,
                    lane: m.grab?,
                })
            })
            .collect();
        // 走査は HashMap なので順が決まらない。掴みは「手前の1本」を選ぶ話に
        // なるので、並びを固定しておく。
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// 掴める帯のうち、点が乗っている物の id。手前の層の別の物に覆われた帯は選ばない。
    /// **何も確保しない。**
    ///
    /// これは**指が動くたびに**呼ばれる。[`Self::scroll_bars`] で Vec を組むと、1 移動に
    /// つき面の数だけ `String` を作ることになる
    /// ([#80](https://github.com/Mutafika/sabitori/issues/80) で毎フレームの
    /// 確保を落としたのと同じ話)。
    ///
    /// 押しと hover のどちらもこれで選ぶ ── 別々に選ぶと、光っていない帯を掴むことになる。
    pub fn scroll_bar_id_at(&self, x: f32, y: f32) -> Option<&str> {
        let mut best: Option<&str> = None;
        for (id, m) in &self.scroll_measures {
            let Some(lane) = m.grab else { continue };
            if m.content_height <= m.viewport_height + 1.0 {
                continue;
            }
            if !crate::scrollbar::lane_has(m.rect, lane, x, y) {
                continue;
            }
            if best.is_none_or(|b| id.as_str() < b) && !self.covered(m, Point::new(x, y)) {
                best = Some(id.as_str());
            }
        }
        best
    }

    /// `pt` で、`m` の面より前に手前の層 (`.overlay()` / `overlay_view`) の別の物があるか。
    ///
    /// menu が開いている間の押しは menu を閉じる物で、下の帯を掴む物ではない。面そのものが
    /// 手前の層にあるとき (`modal` の中身など) は、さらにその上に出ている物だけを数える。
    fn covered(&self, m: &ScrollMeasure, pt: Point) -> bool {
        self.hit_regions
            .iter()
            .take_while(|r| r.element_index != m.elements.start)
            .any(|r| r.overlay && r.rect.contains(pt) && !m.elements.contains(&r.element_index))
    }

    /// Topmost **interactive** hit region under `(x, y)`, if any. Regions are
    /// stored front-to-back, so the first match is the visually topmost one.
    ///
    /// `.role()` / `.label()` だけを持つ意味専用の領域は透過する
    /// ([`HitRegion::is_interactive`])。 意味の側を舐めたいときは
    /// [`BuildResult::hit_regions`] を直に見ること。
    pub fn hit_region_at(&self, x: f32, y: f32) -> Option<&HitRegion> {
        let pt = Point::new(x, y);
        self.hit_regions
            .iter()
            .find(|r| r.is_interactive() && r.rect.contains(pt))
    }

    /// Whether the UI wants pointer input at `(x, y)` — i.e. the point is
    /// over any interactive region (id-bearing, clickable, hoverable,
    /// focusable, draggable or drop zone). egui の `wants_pointer_input()`
    /// 相当の素材: 3D ビューポートを持つホストアプリは、 これが true の間
    /// カメラ操作を抑止する。 Note: 装飾だけの背景 div は hit region を
    /// 持たない — ポインタをブロックしたいパネルには `.id()` を付けること。
    pub fn wants_pointer(&self, x: f32, y: f32) -> bool {
        self.hit_region_at(x, y).is_some()
    }

    /// Screen-space rect of the (first) hit region carrying `id`, if it
    /// was laid out this frame. ドラッグ系ウィジェット（Slider のトラック
    /// 座標）やオーバーレイのアンカー（Dropdown のトリガー矩形）を、
    /// 埋め込みホストがレイアウト結果から引くための口。
    pub fn region_rect(&self, id: &str) -> Option<Rect> {
        self.hit_regions
            .iter()
            .find(|r| r.id.as_deref() == Some(id))
            .map(|r| r.rect)
    }
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// 1 回の整形を決めるパラメータ一式。
///
/// [`TextMeasure`] の各メソッドが同じものを 6 個ずつ並べて受け取っていたのを
/// 束ねたもの。 引数の順番違いで `bold` と `monospace` を取り違える、 という
/// 事故が起きない。
#[derive(Clone, Copy, Debug)]
pub struct TextShape<'a> {
    pub font_size: f32,
    pub bold: bool,
    pub monospace: bool,
    pub font_family: Option<&'a str>,
    /// 折り返し幅。 `None` は折り返さない (1 行として扱う)。
    pub wrap_width: Option<f32>,
    pub typo: Typography,
}

impl TextShape<'_> {
    /// 折り返さない既定の整形。 サイズだけ指定して作る。
    pub fn new(font_size: f32) -> Self {
        Self {
            font_size,
            bold: false,
            monospace: false,
            font_family: None,
            wrap_width: None,
            typo: Typography::default(),
        }
    }

    pub fn bold(mut self, v: bool) -> Self {
        self.bold = v;
        self
    }

    pub fn monospace(mut self, v: bool) -> Self {
        self.monospace = v;
        self
    }

    pub fn family(self, v: Option<&str>) -> TextShape<'_> {
        TextShape { font_family: v, ..self }
    }

    /// 折り返し幅を与える。 **これを渡さない限り複数行にはならない。**
    pub fn wrap(mut self, width: f32) -> Self {
        self.wrap_width = Some(width);
        self
    }

    pub fn typography(mut self, typo: Typography) -> Self {
        self.typo = typo;
        self
    }
}

/// 折り返しを考慮したキャレットの置き場所。
///
/// [`TextMeasure::caret_pos`] が返す。 座標はテキストの原点 (整形した箱の
/// 左上) からの相対。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CaretPos {
    /// 視覚行の中での x。
    pub x: f32,
    /// 視覚行の上端 y。
    pub y: f32,
    /// その行の高さ。 キャレットの縦棒の高さに使う。
    pub line_height: f32,
    /// 0 始まりの**視覚行**番号。 `\n` で分かれた論理行ではなく、 折り返し後の
    /// 行。 ↑↓ 移動はこちらで数えないと、 長い段落の中で 1 回押しただけで
    /// 段落ごと飛ぶ。
    pub line: usize,
}

/// Measure text to determine its intrinsic size.
///
/// Implement this trait on your text renderer to get accurate text layout.
/// When not provided, `build_tree` falls back to a character-count estimate.
///
/// Uses `&self` (not `&mut self`) so it can be shared across recursive calls.
/// Implementors should use interior mutability (e.g. `RefCell`) if needed.
///
/// # 折り返し系の 3 つは既定実装を持たない
///
/// [`Self::caret_pos`] / [`Self::offset_at`] / [`Self::range_rects`] は必須。
/// 「1 行目の x だけ返す」ような既定を置くと、 折り返した瞬間に**黙って**
/// 嘘の座標を返す実装が出来上がる — キャレットが 1 行目に貼り付いたまま、
/// クリックした場所と違う位置にカーソルが飛ぶ、 という形で出る。
/// 実装しないと選べないので、 各ホストが「実フォントで測る」か
/// 「等幅で概算する」かを必ず 1 回考えることになる。
pub trait TextMeasure {
    /// Returns the box the text occupies plus its first baseline, in logical
    /// pixels.
    ///
    /// `max_width` constrains the shaping pass so that the height reflects the
    /// true number of wrapped lines. Pass `None` for natural (single-line) width.
    ///
    /// `max_lines`, when `Some(n)`, caps the reported height at `n` lines —
    /// this MUST match the render-time `max_lines` truncation, otherwise a
    /// clamped label is laid out at its full wrapped height and mis-centers in
    /// a fixed-height parent (long text floats out of its box).
    ///
    /// Layout itself only needs [`TextMetrics::size`]; `baseline` is carried
    /// for hosts that anchor text on the baseline rather than the box (CAD/DXF
    /// annotations, PDF output) and would otherwise have to re-shape the string
    /// against their own font stack to find it.
    fn measure(
        &self,
        content: &str,
        font_size: f32,
        bold: bool,
        monospace: bool,
        font_family: Option<&str>,
        max_width: Option<f32>,
        max_lines: Option<u32>,
        typo: Typography,
    ) -> TextMetrics;

    /// `byte_offset` にキャレットを置いたときの位置。
    ///
    /// `byte_offset` が文字境界でなければ、 直前の境界まで戻して答えること
    /// (panic しない)。 文字列末尾を渡すのは正当 — 末尾にキャレットは置ける。
    ///
    /// 末尾が `\n` のとき、 キャレットは**次の空行の先頭**に来ること。
    /// ここを間違えると、 改行を打った瞬間にキャレットが前の行末に残る。
    fn caret_pos(&self, content: &str, byte_offset: usize, shape: TextShape<'_>) -> CaretPos;

    /// テキスト原点からの相対座標 `point` に最も近いキャレット位置のバイト
    /// 添字。 クリックでカーソルを置くのに使う。
    ///
    /// 範囲外の座標も**必ず何かを返す** — 上に外れたら先頭、 下に外れたら
    /// 末尾、 行の右に外れたらその行の末尾。 `Option` にすると、 欄の余白を
    /// クリックしたときに「何も起きない」になる。
    fn offset_at(&self, content: &str, point: (f32, f32), shape: TextShape<'_>) -> usize;

    /// バイト範囲 `range` が占める矩形。 **視覚行ごとに 1 個**返る。
    ///
    /// 選択範囲の塗りと、 IME 変換中の下線に使う。 折り返しをまたぐ選択が
    /// 1 個の矩形で返ると、 行間の余白まで塗って別の行に食い込む。
    fn range_rects(
        &self,
        content: &str,
        range: (usize, usize),
        shape: TextShape<'_>,
    ) -> Vec<Rect>;
}

/// 実フォントを持たないホスト向けの、 等幅近似によるキャレット計算。
///
/// 1 文字 = `char_w`、 1 行 = `line_h` の決め打ちで、 **折り返しは模さない**
/// (`\n` で分かれた論理行だけ数える)。 プロポーショナル書体では実物とずれる。
///
/// [`TextMeasure`] の折り返し系 3 つを既定実装にせず必須にしたのは、 この近似を
/// 黙って使われると「キャレットがクリック位置とずれる」が原因不明のまま残る
/// から。 使うなら**明示的にここを呼ぶ**こと — テスト用スタブとヘッドレスの
/// [`Harness`](https://docs.rs/sabitori) がそうしている。
///
/// 折り返しを模さないのは意図的で、 同じ理由。 中途半端に折り返すと、 箱の
/// 高さを返す `measure` 側と食い違って**内部で辻褄が合わなくなる**。
pub mod approx_caret {
    use super::{CaretPos, Rect};

    /// `byte_offset` が何番目の論理行の行頭から何文字目かを返す。
    fn line_of(content: &str, byte_offset: usize) -> (usize, usize, &str) {
        let n = byte_offset.min(content.len());
        let mut acc = 0usize;
        for (i, line) in content.split('\n').enumerate() {
            let end = acc + line.len();
            if n <= end {
                let mut cut = n - acc;
                while cut > 0 && !line.is_char_boundary(cut) {
                    cut -= 1;
                }
                return (i, acc, &line[..cut]);
            }
            acc = end + 1;
        }
        (0, 0, "")
    }

    pub fn caret_pos(content: &str, byte_offset: usize, char_w: f32, line_h: f32) -> CaretPos {
        let (line, _, before) = line_of(content, byte_offset);
        CaretPos {
            x: before.chars().count() as f32 * char_w,
            y: line as f32 * line_h,
            line_height: line_h,
            line,
        }
    }

    pub fn offset_at(content: &str, point: (f32, f32), char_w: f32, line_h: f32) -> usize {
        let (x, y) = point;
        let target = (y / line_h.max(f32::EPSILON)).floor().max(0.0) as usize;
        let mut acc = 0usize;
        let mut last = 0usize;
        for (i, line) in content.split('\n').enumerate() {
            if i == target {
                let cols = (x / char_w.max(f32::EPSILON)).round().max(0.0) as usize;
                let take: usize = line.chars().take(cols).map(char::len_utf8).sum();
                return acc + take;
            }
            last = acc + line.len();
            acc = last + 1;
        }
        last
    }

    pub fn range_rects(
        content: &str,
        range: (usize, usize),
        char_w: f32,
        line_h: f32,
    ) -> Vec<Rect> {
        let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
        let mut out = Vec::new();
        let mut acc = 0usize;
        for (i, line) in content.split('\n').enumerate() {
            let (ls, le) = (acc, acc + line.len());
            if hi > ls && lo < le {
                let a = lo.clamp(ls, le) - ls;
                let b = hi.clamp(ls, le) - ls;
                let x0 = line[..a].chars().count() as f32 * char_w;
                let x1 = line[..b].chars().count() as f32 * char_w;
                if x1 > x0 {
                    out.push(Rect::new(x0, i as f32 * line_h, x1 - x0, line_h));
                }
            }
            acc = le + 1;
        }
        out
    }
}

/// Build an element tree into render commands and hit regions.
///
/// `viewport_width` and `viewport_height` define the available layout space
/// in logical pixels. Uses a rough estimate for text size.
pub fn build_tree(root: &Element, viewport_width: f32, viewport_height: f32) -> BuildResult {
    build_tree_impl(root, viewport_width, viewport_height, None, &Default::default())
}

/// Like [`build_tree`], but also reports the absolute Y of every element whose
/// id is in `probes`, in [`BuildResult::probe_positions`] — including elements
/// that are scrolled out of view and therefore absent from `hit_regions`.
pub fn build_tree_probed(
    root: &Element,
    viewport_width: f32,
    viewport_height: f32,
    probes: &std::collections::HashSet<String>,
) -> BuildResult {
    build_tree_impl(root, viewport_width, viewport_height, None, probes)
}

/// Build an element tree with accurate text measurement.
///
/// Like [`build_tree`], but uses the provided [`TextMeasure`] to compute
/// exact text dimensions instead of a character-count estimate.
pub fn build_tree_measured(
    root: &Element,
    viewport_width: f32,
    viewport_height: f32,
    measurer: &dyn TextMeasure,
) -> BuildResult {
    build_tree_impl(root, viewport_width, viewport_height, Some(measurer), &Default::default())
}

/// [`build_tree_measured`] + probes. See [`BuildResult::probe_positions`].
pub fn build_tree_measured_probed(
    root: &Element,
    viewport_width: f32,
    viewport_height: f32,
    measurer: &dyn TextMeasure,
    probes: &std::collections::HashSet<String>,
) -> BuildResult {
    build_tree_impl(root, viewport_width, viewport_height, Some(measurer), probes)
}

fn build_tree_impl(
    root: &Element,
    viewport_width: f32,
    viewport_height: f32,
    measurer: Option<&dyn TextMeasure>,
    probes: &std::collections::HashSet<String>,
) -> BuildResult {
    let mut taffy: TaffyTree<TextNodeContext> = TaffyTree::new();

    // Phase 1: create Taffy nodes (bottom-up). Attach text context to leaf
    // text/button nodes so the measure_fn can re-measure under width constraints.
    let root_node = create_taffy_node(&mut taffy, root, &measurer, false, false);

    // Phase 2: compute layout. If a measurer is available, use it via
    // compute_layout_with_measure; text nodes will be re-shaped under the
    // actual available width so wrapped height is correct.
    compute_layout_for(&mut taffy, root_node, viewport_width, viewport_height, measurer);

    // Phase 2.5: 浮かせる要素 (`Element::anchor_to`) の位置を、貼り付け先の
    // 箱から決める。アンカーが 1 つも無ければ即座に空で返る。
    let anchor_positions = resolve_anchors(
        &mut taffy,
        root,
        root_node,
        viewport_width,
        viewport_height,
        measurer,
    );

    // Phase 2.6: マスク (`Element::mask`) を、それぞれの要素の箱の大きさで別に組む。
    // 子に混ぜないので、本体のレイアウト (文字の大きさの測り方も) は変わらない。
    let mut masks = std::collections::HashMap::new();
    layout_masks(&mut taffy, root, root_node, measurer, &mut masks);

    // Phase 3: walk tree, collect absolute positions, emit render commands
    // 層の番号 → 描画リスト (0 が普通の層 = `render_list`)
    let mut render_lists: std::collections::BTreeMap<u8, RenderList> = std::collections::BTreeMap::new();
    render_lists.insert(0, RenderList::new());
    let mut overlay_list = RenderList::new();
    let mut hit_regions: Vec<HitRegion> = Vec::new();
    // Overlay subtrees (.overlay() flag) get their hit regions collected
    // separately so they can be spliced in front of `hit_regions` after
    // the tree walk. This makes a context menu / popup returned from
    // `view()` intercept clicks before underlying UI — without the caller
    // needing to use a dedicated `overlay_view()` hook.
    let mut overlay_hit_regions: Vec<HitRegion> = Vec::new();
    let mut scroll_measures = std::collections::HashMap::new();
    let mut element_counter: usize = 0;
    let mut probe_positions = std::collections::HashMap::new();
    let mut backdrops = Vec::new();

    emit_commands(
        &taffy,
        root,
        root_node,
        0.0,
        0.0,
        1.0,
        &mut render_lists,
        &mut overlay_list,
        &mut hit_regions,
        &mut overlay_hit_regions,
        &mut backdrops,
        &mut scroll_measures,
        &mut element_counter,
        false,
        0,
        false,
        1.0,
        None,
        false,
        probes,
        &mut probe_positions,
        &anchor_positions,
        &masks,
        (0.0, 0.0),
        None,
        None,
    );

    // Reverse each list so front-most (last drawn) comes first for picking,
    // then prepend overlay regions — they always pick before base regions.
    hit_regions.reverse();
    // 手前の層が先 (同じ層の中は描いた順の逆のまま: 安定な並べ替え)
    hit_regions.sort_by_key(|r| std::cmp::Reverse(r.layer));
    overlay_hit_regions.reverse();
    let mut combined = Vec::with_capacity(overlay_hit_regions.len() + hit_regions.len());
    combined.extend(overlay_hit_regions);
    combined.extend(hit_regions);
    let hit_regions = combined;

    let mut overflows = Vec::new();
    let viewport = Rect::new(0.0, 0.0, viewport_width, viewport_height);
    let mut path = Vec::new();
    collect_overflows(
        &taffy,
        root,
        root_node,
        0,
        Some(viewport),
        None,
        (0.0, 0.0),
        (0.0, 0.0),
        &anchor_positions,
        &mut path,
        &mut overflows,
    );

    let render_list = render_lists.remove(&0).unwrap_or_default();
    let layer_lists: Vec<(u8, RenderList)> = render_lists.into_iter().filter(|(_, l)| !l.commands.is_empty()).collect();
    BuildResult {
        render_list,
        overlay_list,
        layer_lists,
        hit_regions,
        scroll_measures,
        probe_positions,
        overflows,
        backdrops,
    }
}

/// 格子 ([#102](https://github.com/Mutafika/sabitori/issues/102)): 背景は行ごとに
/// 同じ色の続きを矩形 1 つにまとめ、下線・取り消し線も矩形で出す。字形は
/// [`RenderCommand::CellGrid`] 1 つにまとめて描画側へ渡す (文字単位でキャッシュ
/// して `col * cell_w` に置くのは描画側の仕事)。
fn emit_cell_grid(
    target: &mut RenderList,
    cg: &crate::element::CellGridKind,
    style: &ElementStyle,
    element: &Element,
    index: usize,
    abs_x: f32,
    abs_y: f32,
    scale: f32,
    opacity: f32,
    clip: Option<Rect>,
    backdrop: Option<Color>,
) {
    use crate::cell_grid::CellFlags;
    let grid = &cg.grid;
    let (cw, ch) = (cg.cell_w * scale, cg.cell_h * scale);
    let cache_key = element.id.as_deref().map(|id| {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        id.hash(&mut h);
        h.finish()
    });
    let draw = crate::render_list::CellGridDraw {
        element_index: index,
        origin: Point::new(abs_x, abs_y),
        cell_w: cw,
        cell_h: ch,
        font_size: style.font_size * scale,
        grid: grid.clone(),
        opacity,
        font_family: style.font_family.clone(),
        cache_key,
        backdrop,
    };
    // 背景と線も見えている行だけ。スクロールの中の長いログで、見えない行の
    // 矩形を毎フレーム出さない。
    let rows = draw.visible_rows(clip);
    let rect = |col: usize, row: usize, cols: usize, y: f32, h: f32, color: Color| {
        RenderCommand::Rect(RectDraw {
            rect: Rect::new(abs_x + col as f32 * cw, abs_y + row as f32 * ch + y, cols as f32 * cw, h),
            fill_color: apply_opacity(color, opacity),
            ..Default::default()
        })
    };
    for row in rows.clone() {
        for (col, len, color) in grid.bg_runs(row) {
            target.commands.push(rect(col, row, len, 0.0, ch, color));
        }
    }
    // 線の太さは字の大きさに合わせる (最低 1px)。下線はセルの下から 1 本ぶん上、
    // 取り消し線はセルの真ん中。
    let line = (style.font_size * scale / 14.0).max(1.0);
    for row in rows {
        for (col, cell) in grid.row(row).iter().enumerate() {
            let fg = if cell.flags.contains(CellFlags::DIM) { cell.fg.with_alpha(cell.fg.a * 0.5) } else { cell.fg };
            if cell.flags.contains(CellFlags::UNDERLINE) {
                target.commands.push(rect(col, row, 1, ch - line * 2.0, line, fg));
            }
            if cell.flags.contains(CellFlags::STRIKE) {
                target.commands.push(rect(col, row, 1, (ch - line) * 0.5, line, fg));
            }
        }
    }
    target.commands.push(RenderCommand::CellGrid(draw));
}

// ---------------------------------------------------------------------------
// Phase 4: はみ出しの検出 (#95)
// ---------------------------------------------------------------------------

/// これより小さいはみ出しは丸めの誤差として数えない。
const OVERFLOW_EPSILON: f32 = 0.5;

/// 経路の 1 段。`#id` か `種類[番号]` (文字なら先頭の数文字も添える)。
pub fn path_segment(element: &Element, index: usize) -> String {
    if let Some(id) = element.id.as_deref() {
        return format!("#{id}");
    }
    let snippet = |s: &str| {
        let head: String = s.chars().take(12).collect();
        if head.len() < s.len() { format!("{head}…") } else { head }
    };
    match &element.kind {
        ElementKind::Div => format!("div[{index}]"),
        ElementKind::Text { content } => format!("text[{index}](\"{}\")", snippet(content)),
        ElementKind::Button { label, .. } => format!("button[{index}](\"{}\")", snippet(label)),
        ElementKind::Image { .. } => format!("image[{index}]"),
        ElementKind::Arc(_) => format!("arc[{index}]"),
        ElementKind::Polyline(_) => format!("polyline[{index}]"),
        ElementKind::Goo(_) => format!("goo[{index}]"),
        ElementKind::Path(_) => format!("path[{index}]"),
        ElementKind::CellGrid(_) => format!("cell_grid[{index}]"),
    }
}

/// 木を下りながら、子の箱が親の箱 (padding を含む) を越えた所を拾う。
///
/// **レイアウトが置いた位置で比べる** — 見た目だけの移動 (`translate` / `scale`)
/// は数えない。ばねで滑り込む引き出しや、ホバーで少し大きくなるボタンは崩れでは
/// ない (数えると、開きかけの引き出しが「左に 280px はみ出している」と出る)。
/// スクロール・sticky・アンカーは位置そのものを決めるので、`emit_commands` と
/// 同じく効かせる。
///
/// 親の padding の中へ出るのは数えない — 本文を padding の溝まで広げて
/// スクロールの帯をそこへ置く、のような意図した使い方がある (modal の本文)。
fn collect_overflows<'a>(
    taffy: &TaffyTree<TextNodeContext>,
    element: &'a Element,
    taffy_node: taffy::NodeId,
    index: usize,
    // 親の箱 (画面座標)。`None` = 親が切る入れ物なので見ない。
    parent_box: Option<Rect>,
    // 祖先の切る入れ物が見せている範囲 (画面座標)。
    clip: Option<Rect>,
    parent_origin: (f32, f32),
    parent_scroll: (f32, f32),
    anchor_positions: &std::collections::HashMap<taffy::NodeId, (f32, f32)>,
    // 根からの (要素, 兄弟の中の番号)。文字列にするのは見つけた時だけ —
    // 要素ごとに作ると毎フレームの確保が木の大きさに比例する (#80)。
    path: &mut Vec<(&'a Element, usize)>,
    out: &mut Vec<LayoutOverflow>,
) {
    // 丸める前の値で比べる (#104)。taffy の丸めは、位置を親からの相対のまま丸め、
    // 幅を累計の右端の差で出すので、丸めた位置を足し上げると 1px 食い違う
    // (小数幅の `fr` の列で、右に寄せた子が親より 1px 出て見える)。崩れではない。
    if element.style.hidden {
        return;
    }
    let layout = taffy.unrounded_layout(taffy_node);
    let style = &element.style;
    let mut x = parent_origin.0 + layout.location.x;
    let mut y = parent_origin.1 + layout.location.y;
    if style.sticky_x {
        x += parent_scroll.0;
    }
    if style.sticky_y {
        y += parent_scroll.1;
    }
    let anchored = anchor_positions.get(&taffy_node);
    if let Some(&(ax, ay)) = anchored {
        x = ax;
        y = ay;
    }
    let rect = Rect::new(x, y, layout.size.width, layout.size.height);

    path.push((element, index));

    // 浮かせた要素・印を付けた要素は、親に対しては見ない (中身は見る)。
    let floats = style.position == Position::Absolute
        || anchored.is_some()
        || style.anchor.is_some()
        || element.overlay
        || style.allow_overflow;
    if let (Some(pb), false) = (parent_box, floats) {
        let over = |v: f32, slack: f32| if v > OVERFLOW_EPSILON + slack { v } else { 0.0 };
        // 文字の箱は行の高さ (字の大きさ × 行の高さの倍率) で、上下に行間の半分ずつ
        // 墨の無い余白を持つ。小さな四角に 1 字置いたアイコンやバッジでは、この
        // 余白だけが箱の外に出る — 見た目は崩れていないので、縦はそこまで数えない。
        let leading = match element.kind {
            ElementKind::Text { .. } => {
                let line = style.typography().line_height.unwrap_or(1.4);
                ((line - 1.0) * 0.5).max(0.0) * style.font_size
            }
            _ => 0.0,
        };
        let by = crate::Edges::new(
            over(pb.origin.y - rect.origin.y, leading),
            over(rect.origin.x + rect.size.width - (pb.origin.x + pb.size.width), 0.0),
            over(rect.origin.y + rect.size.height - (pb.origin.y + pb.size.height), leading),
            over(pb.origin.x - rect.origin.x, 0.0),
        );
        if by != crate::Edges::default() {
            out.push(LayoutOverflow {
                id: element.id.clone(),
                path: path
                    .iter()
                    .map(|&(e, i)| path_segment(e, i))
                    .collect::<Vec<_>>()
                    .join(" > "),
                rect,
                parent: pb,
                by,
                clip,
            });
        }
    }

    // 子から見た親の箱 = この要素の箱。切る入れ物なら見ない。
    let clips = matches!(style.overflow, Overflow::Hidden | Overflow::Scroll);
    let inner = if clips { None } else { Some(rect) };
    let child_clip = if clips {
        Some(match clip {
            Some(c) => c.intersect(&rect).unwrap_or(Rect::new(rect.origin.x, rect.origin.y, 0.0, 0.0)),
            None => rect,
        })
    } else {
        clip
    };
    let child_origin = if clips { (x - style.scroll_x, y - style.scroll_y) } else { (x, y) };
    let child_scroll = if clips { (style.scroll_x, style.scroll_y) } else { parent_scroll };

    // `taffy.children()` は Vec を作るので、毎フレーム全ノードでは呼ばない。
    for (i, child) in element.children.iter().enumerate() {
        if let Ok(node) = taffy.child_at_index(taffy_node, i) {
            collect_overflows(
                taffy, child, node, i, inner, child_clip, child_origin, child_scroll,
                anchor_positions, path, out,
            );
        }
    }
    path.pop();
}

// ---------------------------------------------------------------------------
// Phase 1: create Taffy nodes
// ---------------------------------------------------------------------------

/// Per-node context Taffy hands back to the measure_fn for leaf text/button
/// elements. For non-text leaves (images, empty divs) we attach `None`.
#[derive(Clone, Debug)]
pub struct TextNodeContext {
    /// 文字列は `Arc<str>` で持ち回す — 毎フレームの複製を避けるため (#80)。
    pub content: std::sync::Arc<str>,
    pub font_size: f32,
    pub bold: bool,
    pub monospace: bool,
    /// Specific font family override (see `ElementStyle::font_family`).
    pub font_family: Option<String>,
    /// The node's own padding. Only set for button-kind leaves.
    ///
    /// **Not added to the measured size** — taffy's leaf layout
    /// (`compute_leaf_layout`) treats what the measure returns as the
    /// content box and adds the node's style padding itself. Adding it here
    /// too counted a button's padding twice (#112). It is only used to turn a
    /// border-box `known.width` into the width the label is shaped at.
    pub padding: (f32, f32, f32, f32), // (top, right, bottom, left)
    /// Extended typography (weight / letter-spacing / line-height) so the
    /// measure pass matches what the render pass will shape.
    pub typo: Typography,
    /// Line cap (`max_lines`) so the measured height matches the render-time
    /// truncation. Without it a clamped label measures at full wrapped height.
    pub max_lines: Option<u32>,
    /// 縦書き。大きさは字数と升目から決まる ([`crate::vertical::vertical_extent`])。
    pub vertical: bool,
}

/// Taffy measure_fn callback for leaf text nodes. Calls the user-supplied
/// `TextMeasure` with the `available_space` width, so shaping uses the
/// constrained width and returns a height that reflects actual wrapped lines.
fn measure_text_leaf(
    measurer: &dyn TextMeasure,
    known: TaffySize<Option<f32>>,
    avail: TaffySize<AvailableSpace>,
    ctx: Option<&mut TextNodeContext>,
) -> TaffySize<f32> {
    if let (Some(w), Some(h)) = (known.width, known.height) {
        return TaffySize { width: w, height: h };
    }
    let Some(ctx) = ctx else {
        // Non-text leaf: defer to known / zero.
        return TaffySize {
            width: known.width.unwrap_or(0.0),
            height: known.height.unwrap_or(0.0),
        };
    };

    // Translate Taffy's AvailableSpace to a max_width for shaping.
    // MinContent → unconstrained (we'll still clamp later).
    // MaxContent → unconstrained (report natural width).
    // Definite(w) → w as is: `compute_leaf_layout` has already taken the
    //   node's padding / border off, so it is the content width.
    //
    // `known` is the node's border-box size (taffy passes it through
    // untouched), so a known width does need the padding taken off.
    // Everything returned is the **content** box — taffy adds the padding
    // back around it (#112).
    let (pad_top, pad_right, pad_bottom, pad_left) = ctx.padding;
    // 縦書きは字数と升目から決まる。折り返すのは高さ (決まっていれば)。
    if ctx.vertical {
        let max_height = match known.height {
            Some(h) => Some((h - pad_top - pad_bottom).max(0.0)),
            None => match avail.height {
                AvailableSpace::Definite(h) => Some(h.max(0.0)),
                _ => None,
            },
        };
        let (w, h) = crate::vertical::vertical_extent(&ctx.content, ctx.font_size, &ctx.typo, max_height);
        return TaffySize {
            width: known.width.map_or(w, |kw| (kw - pad_left - pad_right).max(0.0)),
            height: known.height.map_or(h, |kh| (kh - pad_top - pad_bottom).max(0.0)),
        };
    }
    // Shape at the node's already-resolved width when Taffy has fixed it (explicit
    // `.w()`), and only fall back to `avail`. Deriving max_width solely from `avail`
    // shaped a width-constrained text node (known.width=Some, avail=MaxContent)
    // unconstrained → measured as 1 line while it rendered wrapped → overlapping
    // rows/paragraphs (surfaced on iOS, where Taffy takes that probe path).
    let max_width = match known.width {
        Some(w) => Some((w - pad_left - pad_right).max(0.0)),
        None => match avail.width {
            AvailableSpace::Definite(w) => Some(w.max(0.0)),
            AvailableSpace::MinContent | AvailableSpace::MaxContent => None,
        },
    };

    let metrics = measurer.measure(
        &ctx.content,
        ctx.font_size,
        ctx.bold,
        ctx.monospace,
        ctx.font_family.as_deref(),
        max_width,
        ctx.max_lines,
        ctx.typo,
    );

    // Layout uses the box only — the baseline rides along for hosts that need
    // it (see `TextMeasure::measure`) and never affects taffy.
    let size = metrics.size;
    let w = known.width.map_or(size.width, |w| (w - pad_left - pad_right).max(0.0));
    let h = known.height.map_or(size.height, |h| (h - pad_top - pad_bottom).max(0.0));
    TaffySize { width: w, height: h }
}

fn create_taffy_node(
    taffy: &mut TaffyTree<TextNodeContext>,
    element: &Element,
    measurer: &Option<&dyn TextMeasure>,
    parent_scrolls: bool,
    // 親が横に並べる (flex の row)。文字を 1 行で切るかの判断に使う (#109)。
    in_row: bool,
) -> taffy::NodeId {
    // A scroll container's direct children must keep their natural size along the
    // scroll axis. Otherwise the default `flex_shrink: 1` squeezes them down to
    // the (definite) viewport height, so the measured content extent never
    // exceeds the viewport and there's nothing to scroll — `overflow_scroll`
    // silently does nothing. Pinning shrink to 0 lets content overflow + scroll.
    let this_scrolls = element.style.overflow == Overflow::Scroll;

    // Recursively create child nodes first
    let child_ids: Vec<taffy::NodeId> = element
        .children
        .iter()
        .map(|child| create_taffy_node(taffy, child, measurer, this_scrolls, lays_out_in_a_row(element)))
        .collect();

    let mut style = convert_to_taffy_style(&element.style, &element.kind, *measurer);
    if parent_scrolls {
        style.flex_shrink = 0.0;
    }
    if shrinks_to_one_line(element, in_row) {
        style.min_size.width = LengthPercentageAuto::length(0.0);
        // 測る物が無いとき、文字の幅は最小幅の見積もりだけで決まっていた。
        // 最小幅を外すなら、見積もりは幅として残す (最小幅が 0 なので縮める。
        // basis にすると、親が中身から大きさを決めるときに数えられず 0 になる)。
        if let (None, ElementKind::Text { content }) = (measurer, &element.kind) {
            let (w, _) = measure_or_estimate(content, &element.style, None);
            style.size.width = taffy::Dimension::length(w);
        }
    }
    let max_lines = effective_max_lines(element, in_row);

    // Attach measure context for leaf text/button nodes so compute_layout_with_measure
    // can re-shape under actual available width.
    let context: Option<TextNodeContext> = if child_ids.is_empty() {
        match &element.kind {
            ElementKind::Text { content } => Some(TextNodeContext {
                content: content.clone(),
                font_size: element.style.font_size,
                bold: element.style.bold,
                monospace: element.style.monospace,
                font_family: element.style.font_family.clone(),
                padding: (0.0, 0.0, 0.0, 0.0),
                typo: element.style.typography(),
                max_lines,
                vertical: element.style.vertical,
            }),
            ElementKind::Button { label, .. } => {
                let pad = resolve_edges_px(&element.style.padding);
                Some(TextNodeContext {
                    content: label.clone(),
                    font_size: element.style.font_size,
                    bold: element.style.bold,
                    monospace: element.style.monospace,
                    font_family: element.style.font_family.clone(),
                    padding: (pad.1, pad.2, pad.3, pad.0), // (top, right, bottom, left)
                    typo: element.style.typography(),
                    max_lines,
                    vertical: false,
                })
            }
            _ => None,
        }
    } else {
        None
    };

    if child_ids.is_empty() {
        match context {
            Some(ctx) => taffy
                .new_leaf_with_context(style, ctx)
                .expect("Failed to create Taffy text leaf"),
            None => taffy.new_leaf(style).expect("Failed to create Taffy leaf"),
        }
    } else {
        taffy
            .new_with_children(style, &child_ids)
            .expect("Failed to create Taffy node")
    }
}

/// 子を横に並べる入れ物か (flex の row)。
fn lays_out_in_a_row(element: &Element) -> bool {
    element.style.display == Display::Flex
        && matches!(element.style.flex_direction, FlexDirection::Row | FlexDirection::RowReverse)
}

/// 横に並んだ文字を、幅が足りなければ縮めて 1 行で「…」にするか (#109)。
///
/// 大きさを何も指定していない `text()` が横並びの中にあるとき。これまでは文字の
/// 最小幅が「1 行に並べた幅」のままで縮まず、隣の固定幅の部品 (鍵・× のボタン) を
/// 行の外へ押し出していた。幅・最小幅・行数のどれかを書いた文字は、書いたとおり:
///
/// - `.max_lines(n)` — n 行まで折り返して、それでも入らなければ「…」
/// - `.min_w(Px(0.0))` — 行数の上限なしで折り返す
/// - `.w(..)` — その幅で折り返す
///
/// 改行 (`\n`) を含む文字は対象外。行を書いた本人が分けているので、1 行に切ると
/// 2 行目から先が消える (コードブロック・複数行のメモ)。
fn shrinks_to_one_line(element: &Element, in_row: bool) -> bool {
    let st = &element.style;
    in_row
        && !st.vertical
        && matches!(&element.kind, ElementKind::Text { content } if !content.contains('\n'))
        && st.width == Dimension::Auto
        && st.min_width == Dimension::Auto
}

/// 描くとき・測るときの行数の上限。
///
/// ボタンの文字は既定で 1 行 (#109)。幅を指定したボタンの文字が折り返して
/// 下へはみ出すより、「…」で切れる方がよい。折り返したいなら `.max_lines(n)`。
fn effective_max_lines(element: &Element, in_row: bool) -> Option<u32> {
    if element.style.max_lines.is_some() {
        return element.style.max_lines;
    }
    match element.kind {
        ElementKind::Button { .. } => Some(1),
        ElementKind::Text { .. } if shrinks_to_one_line(element, in_row) => Some(1),
        _ => None,
    }
}

/// Count elements in a subtree without emitting any render commands.
/// 子を描画順 (奥→手前) に並べた添字列。 並べ替えが要らないときは `None`。
///
/// `z_index` は**兄弟の中でしか効かない**ので、 部分木ごと丸ごと入れ替えれば
/// 済む。 これが安全な唯一の実装で、 出来上がったコマンド列を後から並べ替える
/// のは `PushClip` / `PopClip` の対応が崩れるので出来ない — 持ち上げた子が
/// 親のクリップの外に出てしまう。
///
/// 既定 (全員 `0`) では `None` を返して元の順序をそのまま使う。 毎フレーム
/// 全コンテナで `Vec` を作らないため。
fn paint_order(children: &[Element]) -> Option<Vec<usize>> {
    if children.iter().all(|c| c.style.z_index == 0) {
        return None;
    }
    let mut order: Vec<usize> = (0..children.len()).collect();
    // 安定ソート — 同じ z なら書いた順のまま (後ろが手前)。
    order.sort_by_key(|&i| children[i].style.z_index);
    Some(order)
}

/// Used to keep element_counter consistent when culling off-screen children.
fn count_elements(element: &Element, counter: &mut usize) {
    *counter += 1;
    for child in &element.children {
        count_elements(child, counter);
    }
}

// ---------------------------------------------------------------------------
// Phase 2.5: アンカー解決 (`Element::anchor_to`)
// ---------------------------------------------------------------------------

/// レイアウトを 1 回回す。アンカーの幅合わせで 2 回目を回すので、測定器の
/// 有無で分岐する部分をここに畳んでおく (2 か所に書くと片方だけ直る)。
fn compute_layout_for(
    taffy: &mut TaffyTree<TextNodeContext>,
    root_node: taffy::NodeId,
    viewport_width: f32,
    viewport_height: f32,
    measurer: Option<&dyn TextMeasure>,
) {
    let viewport = TaffySize {
        width: AvailableSpace::Definite(viewport_width),
        height: AvailableSpace::Definite(viewport_height),
    };
    if let Some(m) = measurer {
        taffy
            .compute_layout_with_measure(
                root_node,
                viewport,
                // taffy 0.14 から、measure は `LayoutInput` を受けて
                // `LayoutOutput` を返す形になった。padding / border / aspect-ratio
                // の扱いは `compute_leaf_layout` に任せる — 0.7 のときに taffy が
                // 内側でやっていたのと**同じ関数**なので、渡す measure が同じなら
                // 出てくる数値も同じ。`resolve_calc_value` は calc() を使って
                // いないので 0 を返すだけ (taffy 自身の既定と同じ)。
                |inputs, _id, ctx, style| {
                    taffy::compute_leaf_layout(inputs, style, |_, _| 0.0, |known, avail| {
                        measure_text_leaf(m, known, avail, ctx)
                    })
                },
            )
            .expect("Taffy layout computation failed");
    } else {
        taffy
            .compute_layout(root_node, viewport)
            .expect("Taffy layout computation failed");
    }
}

/// ツリーに [`Element::anchor_to`] が 1 つでもあるか。
///
/// 無いのが普通なので、**無いと分かった時点で以降を全部やらない**。
/// アンカーのためにツリーを 1 周する費用を、使っていないアプリに払わせない。
fn collect_anchor_targets(element: &Element, out: &mut std::collections::HashSet<String>) {
    if let Some(a) = element.style.anchor.as_deref() {
        out.insert(a.to.clone());
    }
    for c in &element.children {
        collect_anchor_targets(c, out);
    }
}

/// 貼り付け先の箱と、浮かせる要素の taffy ノードを集める。
///
/// 位置の計算は [`emit_commands`] と同じ式 — スケール、`translate`、
/// スクロール量まで揃えないと、スクロールした一覧の中のトリガーで
/// メニューだけ置いていかれる。
fn collect_anchor_boxes(
    taffy: &TaffyTree<TextNodeContext>,
    element: &Element,
    taffy_node: taffy::NodeId,
    parent_x: f32,
    parent_y: f32,
    parent_scale: f32,
    parent_scroll: (f32, f32),
    wanted: &std::collections::HashSet<String>,
    rects: &mut std::collections::HashMap<String, Rect>,
    pending: &mut Vec<(taffy::NodeId, Anchor)>,
) {
    // 隠した要素 (と中身) は、貼り付け先にも貼り付ける側にもならない。
    if element.style.hidden {
        return;
    }
    let Ok(layout) = taffy.layout(taffy_node) else { return };
    let style = &element.style;
    let scale = parent_scale * style.scale;
    let mut slot_x = parent_x + (layout.location.x + style.translate_x) * parent_scale;
    let mut slot_y = parent_y + (layout.location.y + style.translate_y) * parent_scale;
    if style.sticky_x {
        slot_x += parent_scroll.0 * parent_scale;
    }
    if style.sticky_y {
        slot_y += parent_scroll.1 * parent_scale;
    }
    let w = layout.size.width * scale;
    let h = layout.size.height * scale;
    let abs_x = slot_x + (layout.size.width * parent_scale - w) * 0.5;
    let abs_y = slot_y + (layout.size.height * parent_scale - h) * 0.5;

    if let Some(id) = element.id.as_deref()
        && wanted.contains(id) {
            rects.insert(id.to_string(), Rect::new(abs_x, abs_y, w, h));
        }
    if let Some(a) = style.anchor.as_deref() {
        pending.push((taffy_node, a.clone()));
    }

    let clips = matches!(style.overflow, Overflow::Hidden | Overflow::Scroll);
    let child_offset_x = if clips { -style.scroll_x } else { 0.0 };
    let child_offset_y = if clips { -style.scroll_y } else { 0.0 };
    let child_scroll = if clips { (style.scroll_x, style.scroll_y) } else { parent_scroll };

    let children = taffy.children(taffy_node).unwrap_or_default();
    for (i, child) in element.children.iter().enumerate() {
        if let Some(&node) = children.get(i) {
            collect_anchor_boxes(
                taffy,
                child,
                node,
                abs_x + child_offset_x * scale,
                abs_y + child_offset_y * scale,
                scale,
                child_scroll,
                wanted,
                rects,
                pending,
            );
        }
    }
}

/// 貼り付け先の箱から、浮かせる要素の左上を決める。
///
/// 開こうとした側に収まらなければ**反対側へ折り返す**。両側とも収まらない
/// ときは、より広いほうへ出して画面内へ寄せる (メニューが画面外に消えるより、
/// 端で切れるほうがまだ操作できる)。
fn place_anchored(
    target: Rect,
    size: (f32, f32),
    anchor: &Anchor,
    viewport_w: f32,
    viewport_h: f32,
) -> (f32, f32) {
    let (w, h) = size;
    let gap = anchor.gap;
    let (mut x, mut y) = match anchor.placement {
        Placement::Below | Placement::Above => {
            let below = target.origin.y + target.size.height + gap;
            let above = target.origin.y - gap - h;
            let fits_below = below + h <= viewport_h;
            let fits_above = above >= 0.0;
            let y = match anchor.placement {
                Placement::Below => {
                    if fits_below || !fits_above {
                        below
                    } else {
                        above
                    }
                }
                _ => {
                    if fits_above || !fits_below {
                        above
                    } else {
                        below
                    }
                }
            };
            (target.origin.x, y)
        }
        Placement::Right | Placement::Left => {
            let right = target.origin.x + target.size.width + gap;
            let left = target.origin.x - gap - w;
            let fits_right = right + w <= viewport_w;
            let fits_left = left >= 0.0;
            let x = match anchor.placement {
                Placement::Right => {
                    if fits_right || !fits_left {
                        right
                    } else {
                        left
                    }
                }
                _ => {
                    if fits_left || !fits_right {
                        left
                    } else {
                        right
                    }
                }
            };
            (x, target.origin.y)
        }
    };
    // 画面内へ寄せる。入り切らない (ビューポートより大きい) ときは左上を優先。
    if x + w > viewport_w {
        x = viewport_w - w;
    }
    if x < 0.0 {
        x = 0.0;
    }
    if y + h > viewport_h {
        y = viewport_h - h;
    }
    if y < 0.0 {
        y = 0.0;
    }
    (x, y)
}

/// 字ごとの色 (`color_spans`) に、文字の色と同じく要素の不透明度を掛ける。掛けないと、
/// 要素を薄くしても色を変えた字だけ濃いまま残る。不透明なら複製しない。
fn fade_spans(
    spans: &Option<std::sync::Arc<[crate::element::ColorSpan]>>,
    opacity: f32,
) -> Option<std::sync::Arc<[crate::element::ColorSpan]>> {
    match spans {
        Some(s) if opacity < 1.0 => {
            Some(s.iter().map(|sp| crate::element::ColorSpan { color: apply_opacity(sp.color, opacity), ..*sp }).collect())
        }
        other => other.clone(),
    }
}

/// 検索のハイライトの色にも、要素の不透明度を掛ける ([`fade_spans`] と同じ理由)。
fn fade_highlights(hl: &[crate::element::HighlightSpec], opacity: f32) -> Vec<crate::element::HighlightSpec> {
    hl.iter()
        .map(|h| crate::element::HighlightSpec {
            color: apply_opacity(h.color, opacity),
            current_color: apply_opacity(h.current_color, opacity),
            ..h.clone()
        })
        .collect()
}

/// リンクの下線の色にも、要素の不透明度を掛ける。
fn fade_links(links: &Option<Vec<crate::element::LinkRange>>, opacity: f32) -> Option<Vec<crate::element::LinkRange>> {
    links.as_ref().map(|ls| {
        ls.iter().map(|l| crate::element::LinkRange { color: apply_opacity(l.color, opacity), ..l.clone() }).collect()
    })
}

/// パス ([`crate::element::path`]) を描く: 塗りは `PathFill`、線は `Polyline` (途中まで・
/// 点線は折れ線の長さで切る)。座標は箱の左上から (`view_box` があれば箱いっぱいに)。
fn emit_path(
    target: &mut RenderList,
    p: &crate::path::PathKind,
    abs_x: f32,
    abs_y: f32,
    w: f32,
    h: f32,
    scale: f32,
    opacity: f32,
) {
    // 座標 → 画面。view_box は縦横比を保って箱の真ん中に。
    let (k, ox, oy) = match p.view_box {
        Some((vx, vy, vw, vh)) if vw > 0.0 && vh > 0.0 => {
            let k = (w / vw).min(h / vh);
            (k, abs_x + (w - vw * k) * 0.5 - vx * k, abs_y + (h - vh * k) * 0.5 - vy * k)
        }
        _ => (scale, abs_x, abs_y),
    };
    let contours = crate::path::flatten(&p.cmds, 0.2, |x, y| (ox + x * k, oy + y * k));
    if contours.is_empty() {
        return;
    }
    let pt = |q: &(f32, f32)| Point::new(q.0, q.1);
    if let Some(fill) = p.fill {
        let closed: Vec<Vec<Point>> =
            contours.iter().filter(|c| c.points.len() >= 3).map(|c| c.points.iter().map(pt).collect()).collect();
        if !closed.is_empty() {
            target.commands.push(RenderCommand::PathFill(PathFillDraw {
                contours: closed,
                color: apply_opacity(fill, opacity),
                even_odd: p.even_odd,
            }));
        }
    }
    if let Some(stroke) = p.stroke {
        let width = (p.stroke_width * k).max(0.0);
        let color = apply_opacity(stroke, opacity);
        let lines = if p.trim == (0.0, 1.0) {
            contours.into_iter().map(|c| c.points).collect()
        } else {
            crate::path::trim(&contours, p.trim.0, p.trim.1)
        };
        let lines: Vec<Vec<(f32, f32)>> = match p.dash {
            Some((on, off)) => lines.iter().flat_map(|l| crate::path::dash(l, on * k, off * k)).collect(),
            None => lines,
        };
        for l in lines {
            // ごく短い切れ端 (途中まで描く `trim` の描き始め、とくにモーションブラーの
            // 標本) は描かない。長さ 0 に近い線は、端の丸だけが点として残る。
            let len: f32 = l.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum();
            if len < 0.5 {
                continue;
            }
            target.commands.push(RenderCommand::Polyline(PolylineDraw { points: l.iter().map(pt).collect(), width, color }));
        }
    }
}

/// マスクを持つ要素のノード → マスクを組んだ根のノード。
type MaskLayouts = std::collections::HashMap<taffy::NodeId, taffy::NodeId>;

/// マスク (`Element::mask`) を、持ち主の箱 (レイアウトの大きさ) を窓として、別の根に
/// 組む (`Percent(100.0)` は持ち主の大きさになる)。持ち主の木には繋がない。マスクを
/// 持つ要素が無ければ木を 1 周するだけ。
fn layout_masks(
    taffy: &mut TaffyTree<TextNodeContext>,
    element: &Element,
    node: taffy::NodeId,
    measurer: Option<&dyn TextMeasure>,
    out: &mut MaskLayouts,
) {
    if element.style.hidden {
        return;
    }
    if let Some(mask) = element.mask.as_deref()
        && let Ok(l) = taffy.layout(node) {
            let (w, h) = (l.size.width, l.size.height);
            let mask_node = create_taffy_node(taffy, mask, &measurer, false, false);
            compute_layout_for(taffy, mask_node, w, h, measurer);
            out.insert(node, mask_node);
        }
    let kids = taffy.children(node).unwrap_or_default();
    for (child, &child_node) in element.children.iter().zip(kids.iter()) {
        layout_masks(taffy, child, child_node, measurer, out);
    }
}

/// 浮かせる要素の画面位置を決める。アンカーが無ければ空の表を返す。
fn resolve_anchors(
    taffy: &mut TaffyTree<TextNodeContext>,
    root: &Element,
    root_node: taffy::NodeId,
    viewport_w: f32,
    viewport_h: f32,
    measurer: Option<&dyn TextMeasure>,
) -> std::collections::HashMap<taffy::NodeId, (f32, f32)> {
    let mut wanted = std::collections::HashSet::new();
    collect_anchor_targets(root, &mut wanted);
    if wanted.is_empty() {
        return std::collections::HashMap::new();
    }

    let mut rects = std::collections::HashMap::new();
    let mut pending: Vec<(taffy::NodeId, Anchor)> = Vec::new();
    collect_anchor_boxes(
        taffy, root, root_node, 0.0, 0.0, 1.0, (0.0, 0.0), &wanted, &mut rects, &mut pending,
    );

    // 幅合わせ (`anchor_match_width`) は**レイアウトに効く**ので、幅を書き換えて
    // もう一度回す。中身の折り返しも新しい幅で決まる。絶対配置なので他の要素は
    // 動かないが、taffy に測り直させないと中身が古い幅のままになる。
    let mut relaid = false;
    for (node, anchor) in &pending {
        if !anchor.match_width {
            continue;
        }
        let Some(target) = rects.get(&anchor.to) else { continue };
        let Ok(style) = taffy.style(*node).cloned() else { continue };
        let mut style = style;
        style.size.width = taffy::Dimension::length(target.size.width);
        if taffy.set_style(*node, style).is_ok() {
            relaid = true;
        }
    }
    if relaid {
        compute_layout_for(taffy, root_node, viewport_w, viewport_h, measurer);
        rects.clear();
        pending.clear();
        collect_anchor_boxes(
            taffy, root, root_node, 0.0, 0.0, 1.0, (0.0, 0.0), &wanted, &mut rects, &mut pending,
        );
    }

    let mut out = std::collections::HashMap::new();
    for (node, anchor) in pending {
        // 相手が今フレームのツリーに居なければ**何もしない**。前フレームの
        // 位置に飛ばすより、書かれた `pos()` のまま出すほうが直せる。
        let Some(target) = rects.get(&anchor.to).copied() else { continue };
        let Ok(layout) = taffy.layout(node) else { continue };
        let size = (layout.size.width, layout.size.height);
        out.insert(node, place_anchored(target, size, &anchor, viewport_w, viewport_h));
    }
    out
}

// ---------------------------------------------------------------------------
// Phase 3: emit render commands
// ---------------------------------------------------------------------------

// Accumulated clip rect (`parent_clip`) from ancestors with overflow
// Hidden/Scroll is threaded through recursion and intersected into each
// hit region. Without this, a scrolled child's hit rect can extend past
// the scroll container and absorb clicks on fixed siblings (toolbars,
// headers) sitting above the container.
/// Record probe positions inside a subtree that is being culled from drawing.
///
/// Culling skips `emit_commands` entirely, so a probed element that happens to be
/// a direct child of a scroll container (or inside a zero-area clip) would never
/// be recorded — even though layout knows exactly where it is. This walks such a
/// subtree for positions only: no draw commands, no hit regions, no measuring.
/// Callers must skip it when `probes` is empty (the common case pays nothing).
fn record_probes(
    taffy: &TaffyTree<TextNodeContext>,
    element: &Element,
    taffy_node: taffy::NodeId,
    parent_x: f32,
    parent_y: f32,
    probes: &std::collections::HashSet<String>,
    probe_positions: &mut std::collections::HashMap<String, f32>,
) {
    if element.style.hidden {
        return;
    }
    let Ok(layout) = taffy.layout(taffy_node) else { return };
    let style = &element.style;
    let abs_x = parent_x + layout.location.x + style.translate_x;
    let abs_y = parent_y + layout.location.y + style.translate_y;
    if let Some(id) = element.id.as_deref()
        && probes.contains(id) {
            probe_positions.insert(id.to_string(), abs_y);
        }
    let children = taffy.children(taffy_node).unwrap_or_default();
    for (i, child) in element.children.iter().enumerate() {
        if let Some(&node) = children.get(i) {
            record_probes(taffy, child, node, abs_x, abs_y, probes, probe_positions);
        }
    }
}

/// 層の境目 ([`Element::layer`] で番号が上がる要素) では、祖先の切り抜きをその層にも積む
/// (切り抜きは祖先の層に積まれているので、そのままだと上の層の中身は切られない)。
fn emit_commands(
    taffy: &TaffyTree<TextNodeContext>,
    element: &Element,
    taffy_node: taffy::NodeId,
    parent_x: f32,
    parent_y: f32,
    parent_opacity: f32,
    render_lists: &mut std::collections::BTreeMap<u8, RenderList>,
    overlay_list: &mut RenderList,
    hit_regions: &mut Vec<HitRegion>,
    overlay_hit_regions: &mut Vec<HitRegion>,
    backdrops: &mut Vec<BackdropRegion>,
    scroll_measures: &mut std::collections::HashMap<String, ScrollMeasure>,
    element_counter: &mut usize,
    in_overlay: bool,
    parent_layer: u8,
    parent_no_select: bool,
    parent_scale: f32,
    parent_clip: Option<Rect>,
    parent_disabled: bool,
    probes: &std::collections::HashSet<String>,
    probe_positions: &mut std::collections::HashMap<String, f32>,
    anchor_positions: &std::collections::HashMap<taffy::NodeId, (f32, f32)>,
    // マスクを持つ要素のノード → マスクを組んだ根のノード。
    masks: &MaskLayouts,
    parent_scroll: (f32, f32),
    parent_owner: Option<&std::sync::Arc<str>>,
    parent_backdrop: Option<Color>,
) {
    let layer = parent_layer.max(element.layer);
    let clip_into_layer = (!in_overlay && !element.overlay && layer > parent_layer).then_some(parent_clip).flatten();
    // 切り抜きを積んだ直後の長さ。中身が何も積まなければ (見えない要素) 積んだ切り抜きを
    // 取り下げる — 空の PushClip / PopClip だけで層ができ、GPU に 1 回余計に出すため。
    let pushed_len = clip_into_layer.map(|c| {
        let list = render_lists.entry(layer).or_default();
        list.commands.push(RenderCommand::PushClip(c));
        list.commands.len()
    });
    emit_commands_inner(
        taffy, element, taffy_node, parent_x, parent_y, parent_opacity, render_lists, overlay_list,
        hit_regions, overlay_hit_regions, backdrops, scroll_measures, element_counter, in_overlay, parent_layer,
        parent_no_select, parent_scale, parent_clip, parent_disabled, probes, probe_positions,
        anchor_positions, masks, parent_scroll, parent_owner, parent_backdrop,
    );
    if let Some(len) = pushed_len {
        let list = render_lists.entry(layer).or_default();
        if list.commands.len() == len {
            list.commands.pop();
        } else {
            list.commands.push(RenderCommand::PopClip);
        }
    }
}

fn emit_commands_inner(
    taffy: &TaffyTree<TextNodeContext>,
    element: &Element,
    taffy_node: taffy::NodeId,
    parent_x: f32,
    parent_y: f32,
    parent_opacity: f32,
    render_lists: &mut std::collections::BTreeMap<u8, RenderList>,
    overlay_list: &mut RenderList,
    hit_regions: &mut Vec<HitRegion>,
    overlay_hit_regions: &mut Vec<HitRegion>,
    backdrops: &mut Vec<BackdropRegion>,
    scroll_measures: &mut std::collections::HashMap<String, ScrollMeasure>,
    element_counter: &mut usize,
    in_overlay: bool,
    // 祖先が決めた層 ([`Element::layer`])。子は下回らない。
    parent_layer: u8,
    // `user-select: none` の継承状態。 ある要素で `.no_select()` が立つと、 そこから
    // 下の TextDraw が全部 `no_select` になる (CSS の `user-select` と同じ継承)。
    parent_no_select: bool,
    // 祖先が課した視覚 scale の累積 (根は 1.0)。 レイアウト空間の px を画面 px に
    // 直す係数で、 opacity と同じく乗算で下りていく。
    parent_scale: f32,
    parent_clip: Option<Rect>,
    // 祖先が無効なら子孫も無効 (HTML の `<fieldset disabled>` と同じ)。
    // 送信中にフォームごと `.disabled(true)` で止められるようにするため。
    // 見た目の `disabled_style` は宣言した要素にだけ畳む (`apply_state_styles`)
    // ので、入れ子にしても薄さは重ならない。
    parent_disabled: bool,
    probes: &std::collections::HashSet<String>,
    probe_positions: &mut std::collections::HashMap<String, f32>,
    // `Element::anchor_to` で貼り付け先から決まった画面位置 (taffy のノード単位)。
    // ここに載っている要素は、taffy が置いた場所ではなくこちらへ出る。
    anchor_positions: &std::collections::HashMap<taffy::NodeId, (f32, f32)>,
    // マスクを持つ要素のノード → マスクを組んだ根のノード。
    masks: &MaskLayouts,
    // いちばん近い「切る入れ物」が子に課しているスクロール量 (素の px)。
    // `sticky_x` / `sticky_y` はこれを打ち消して元の位置に留まる。
    parent_scroll: (f32, f32),
    // id の付いたいちばん近い祖先の id。文字に持たせて、選択範囲をアプリが
    // 安定した位置 (段落の id) に戻せるようにする (#107)。
    parent_owner: Option<&std::sync::Arc<str>>,
    // 祖先の背景を重ねた、この要素の下に見える地の色 (#165)。分からなければ `None`。
    parent_backdrop: Option<Color>,
) {
    // 隠した要素 (`display: none`) は中身ごと描かず、押せもしない。taffy は
    // 中身ごと大きさ 0 に置くので箱のある物は下の「0 は飛ばす」で消えるが、
    // `polyline()` は箱が 0 でも点で描く — ここで止めないと隠した線が残る。
    if element.style.hidden {
        count_elements(element, element_counter);
        return;
    }
    let disabled = parent_disabled || element.disabled;
    // id を持つ要素だけ 1 回確保する。子孫の文字は参照カウントで持ち回す。
    let own_id: Option<std::sync::Arc<str>> = element.id.as_deref().map(std::sync::Arc::from);
    let owner = own_id.as_ref().or(parent_owner);
    let layout = taffy.layout(taffy_node).expect("Missing layout");
    let style = &element.style;
    // `scale` cascades multiplicatively like opacity: `parent_scale` is what
    // ancestors already imposed, `scale` adds this element's own on top and is
    // what everything *inside* it (children, text, radii, borders) is drawn at.
    // Layout is never redone — taffy measured everything at 1.0, so scaling is
    // a pure post-layout transform and siblings never move (the whole point of
    // a press affordance: the button shrinks, the row does not reflow).
    let scale = parent_scale * style.scale;
    // `translate_x/y` are visual-only offsets applied AFTER taffy layout —
    // they shift the rendered rect + hit region without telling taffy, so
    // sibling layout stays put while a hover spring "pulls" or "lifts"
    // this element. Children inherit the shifted origin via abs_x/abs_y.
    // Layout-space offsets arrive in unscaled px, so the *inherited* factor
    // converts them to screen px; this element's own factor is not in play yet.
    let mut slot_x = parent_x + (layout.location.x + style.translate_x) * parent_scale;
    let mut slot_y = parent_y + (layout.location.y + style.translate_y) * parent_scale;
    // 留まる要素は、入れ物が課したスクロール量を打ち消す (`position: sticky`)。
    // 打ち消すだけなので、留まる先は**レイアウトが置いた位置**そのもの。
    if style.sticky_x {
        slot_x += parent_scroll.0 * parent_scale;
    }
    if style.sticky_y {
        slot_y += parent_scroll.1 * parent_scale;
    }
    // 貼り付け先から決まった位置があればそちらへ。子は `abs_x` / `abs_y` から
    // 下りるので、中身も丸ごと一緒に動く。
    if let Some(&(ax, ay)) = anchor_positions.get(&taffy_node) {
        slot_x = ax;
        slot_y = ay;
    }
    let w = layout.size.width * scale;
    let h = layout.size.height * scale;
    // Own scale pivots on the element's center — growing on hover must not
    // shift the top-left corner, or a 1.1 hover would visibly slide the widget.
    let abs_x = slot_x + (layout.size.width * parent_scale - w) * 0.5;
    let abs_y = slot_y + (layout.size.height * parent_scale - h) * 0.5;
    // Opacity cascades multiplicatively: a parent at 0.4 with a child at
    // 0.8 produces an effective 0.32 — matching CSS / SwiftUI / every
    // other tree-based UI system. Without this, fading a popup panel
    // out would only fade its OWN bg, leaving inner text/icons fully
    // opaque against the wallpaper as the panel slid away (the
    // "naked content during close" bug).
    let effective_opacity = parent_opacity * style.opacity;

    let index = *element_counter;
    *element_counter += 1;

    // Determine which list to write to: if this element or any ancestor is
    // overlay, all commands go to the overlay list.
    let use_overlay = in_overlay || element.overlay;
    let layer = parent_layer.max(element.layer);
    let no_select = parent_no_select || element.no_select;
    let target = if use_overlay { &mut *overlay_list } else { render_lists.entry(layer).or_default() };

    // Skip invisible elements.
    //
    // `polyline()` だけは例外。形を決めているのは点であって箱ではないので、
    // 箱が 0 でも描くものがある。`flex_col` の中に置くと高さは中身なり = 0 に
    // なるため、ここで飛ばすと**明示的に大きさを書かない限り 1 本も描かれない**
    // (panic もログも無い)。`arc()` は半径を箱から出すので例外にしない —
    // 0 の箱なら本当に描くものが無い。
    // `goo()` も同じ — 形は 2 つの矩形で決まり、箱は置き場所でしかない。
    let draws_without_a_box = matches!(element.kind, ElementKind::Polyline(_) | ElementKind::Goo(_) | ElementKind::Path(_));
    if (w <= 0.0 || h <= 0.0) && !draws_without_a_box {
        // A zero-sized CLIPPING container (overflow Hidden/Scroll) shows
        // nothing: cull the entire subtree. Recursing here would emit the
        // children UNCLIPPED — taffy still lays them out at their natural
        // content size inside the zero-sized box, and since this early-out
        // never pushes a PushClip, hundreds of scroll rows would render
        // over the rest of the screen (the "flex_1 scroll list squeezed to
        // zero height leaks its rows everywhere" bug).
        if matches!(style.overflow, Overflow::Hidden | Overflow::Scroll) {
            for child in &element.children {
                count_elements(child, element_counter);
            }
            if !probes.is_empty() {
                record_probes(taffy, element, taffy_node, parent_x, parent_y, probes, probe_positions);
            }
            return;
        }
        // overflow: visible — children may legitimately stick out of a
        // zero-sized wrapper; still need to recurse for counter consistency.
        //
        // 大きさ 0 の要素そのものも probe には答える。高さ 0 の目印（「ここへ飛ぶ」
        // アンカー、塊の終わりの印）は probe の典型的な使い道で、描くものが無い
        // からといって位置まで消すと、`probe_positions` から**黙って欠ける**。
        if !probes.is_empty()
            && let Some(id) = element.id.as_deref()
                && probes.contains(id) {
                    probe_positions.insert(id.to_string(), abs_y);
                }
        let taffy_children = taffy.children(taffy_node).unwrap_or_default();
        let z_order = paint_order(&element.children);
        for k in 0..element.children.len() {
            let i = z_order.as_ref().map_or(k, |o| o[k]);
            let child_elem = &element.children[i];
            if let Some(&child_taffy) = taffy_children.get(i) {
                emit_commands(
                    taffy, child_elem, child_taffy,
                    abs_x, abs_y, effective_opacity, render_lists, overlay_list,
                    hit_regions, overlay_hit_regions, backdrops, scroll_measures, element_counter, use_overlay, layer,
                    no_select, scale,
                    parent_clip,
                    disabled,
                    // 大きさ 0 の入れ物は切らない (切るものは上で返している)
                    // ので、留まる相手は親から素通し。塗る物も無いので地も素通し。
                    probes, probe_positions, anchor_positions, masks, parent_scroll, owner,
                    parent_backdrop,
                );
            }
        }
        return;
    }

    let rect = Rect::new(abs_x, abs_y, w, h);

    // 子孫ごと回す要素は、自分の塗りから子の最後までを 1 枚の絵に囲む。閉じるのは
    // この関数の出口 (`PopGroup`)。囲むのは自分の並びだけで、上の層や上掛けへ出る
    // 子孫は囲めない。
    let grouped = style.rotate.abs() > 1e-6
        || style.blur > 0.0
        || style.blend != crate::element::BlendMode::Normal
        || (style.zoom - 1.0).abs() > 1e-6
        || element.mask.is_some();
    if grouped {
        target.commands.push(RenderCommand::PushGroup(GroupDraw {
            pivot: Point::new(abs_x + w * 0.5, abs_y + h * 0.5),
            rotation: style.rotate,
            blur: style.blur.max(0.0),
            blend: style.blend,
            zoom: style.zoom,
        }));
    }

    // 塗りは `style.background` だけを見る。`.accent()` は background にも同じ
    // 色を入れているので、ここで accent を優先する必要は無い — 優先していた
    // 頃は hover / active が background を書き換えても accent に上書きされ、
    // `.accent()` 付きのボタンだけホバー色が出なかった。
    let bg = style.background;

    // Emit rect draw if the element has any visual content.
    //
    // グラデーションは `bg` と別に見る。`bg` はグラデーションの**開始色**でしか
    // ないので、「上が透明・下が不透明」のスクリム (動画や写真の上の文字の下に
    // 敷く定番) は `bg.a == 0` で、ここで丸ごと落ちていた。
    let has_gradient = has_gradient(style);
    let has_visual =
        bg.a > 0.0 || has_gradient || style.border_width > 0.0 || style.shadow.is_some();
    // 自分の字と子が見る地 (#165)。画像の上は場所ごとに色が違うので分からない。
    let backdrop = match element.kind {
        ElementKind::Image { .. } => None,
        _ => backdrop_under(parent_backdrop, apply_opacity(bg, effective_opacity), has_gradient),
    };

    if has_visual {
        let (shadow_color, shadow_offset, shadow_blur, shadow_spread) =
            match &style.shadow {
                Some(s) => (s.color, s.offset, s.blur, s.spread),
                None => (Color::TRANSPARENT, Point::ZERO, 0.0, 0.0),
            };

        target.commands.push(RenderCommand::Rect(RectDraw {
            rect,
            corner_radii: scale_corners(style.corner_radius, scale)
                .clamped_to_size(rect.size.width, rect.size.height),
            fill_color: apply_opacity(bg, effective_opacity),
            border_color: apply_opacity(style.border_color, effective_opacity),
            border_width: style.border_width * scale,
            shadow_color: apply_opacity(shadow_color, effective_opacity),
            shadow_offset: Point::new(shadow_offset.x * scale, shadow_offset.y * scale),
            shadow_blur: shadow_blur * scale,
            shadow_spread: shadow_spread * scale,
            opacity: effective_opacity,
            gradient_angle: style.gradient_angle,
            gradient_end_color: apply_opacity(style.gradient_end, effective_opacity),
            gradient_kind: style.gradient_kind,
            grain: Grain { amount: style.grain.amount * effective_opacity, ..style.grain },
            rotation: style.rotation,
        }));
    }
    if let Some(material) = style.backdrop_blur {
        backdrops.push(BackdropRegion {
            rect,
            corner_radii: scale_corners(style.corner_radius, scale)
                .clamped_to_size(rect.size.width, rect.size.height),
            opacity: effective_opacity,
            material,
            clip: parent_clip,
        });
    }

    // Emit text draw for Text and Button elements
    //
    // 行数の上限は測ったときと同じもの (`effective_max_lines`) を使う。違えば
    // 1 行と測った箱に 2 行描いて、下の行が隣に重なる。
    let max_lines = taffy.get_node_context(taffy_node).map_or(style.max_lines, |c| c.max_lines);
    match &element.kind {
        ElementKind::Text { content } => {
            // padding はレイアウト空間の px なので、描画位置に使う前に scale する
            // （箱だけ縮んで中の字が元の位置に残る、を防ぐ）。
            let padding = scale_edges(resolve_edges_px(&style.padding), scale);
            target.commands.push(RenderCommand::Text(TextDraw {
                element_index: index,
                content: content.clone(),
                position: Point::new(abs_x + padding.0, abs_y + padding.1),
                max_width: (w - padding.0 - padding.2).max(0.0),
                max_height: (h - padding.1 - padding.3).max(0.0),
                font_size: style.font_size * scale,
                color: apply_opacity(style.color, effective_opacity),
                bold: style.bold,
                monospace: style.monospace,
                font_family: style.font_family.clone(),
                max_lines,
                typo: style.typography(),
                color_spans: fade_spans(&style.color_spans, effective_opacity),
                highlight: fade_highlights(&style.highlight, effective_opacity),
                link_ranges: fade_links(&style.link_ranges, effective_opacity),
                // 同じ `style.rotation` が上の RectDraw にも渡っているが、
                // ピボットが違う (rect = 中心 / text = 原点)。TextDraw::rotation 参照。
                rotation: style.rotation,
                no_select,
                owner: owner.cloned(),
                glyph_motion: style.glyph_motion.clone(),
                vertical: style.vertical,
                backdrop,
            }));
        }
        ElementKind::Button { label, .. } => {
            // Button label is centered text (#112) — `button()` sets
            // justify / align center, but a button is a leaf, so taffy has no
            // child to center; the label is centered here instead.
            //
            // 横: 行を padding の内側の幅で中央揃えにする (`text_align` を
            //   書いていれば (既定の `Start` 以外なら) それに従う)。
            // 縦: taffy が measure から受け取ったラベルの高さ (葉の
            //   `scrollable_overflow_rect` = 上 padding + 測った高さ) を使い、
            //   内側の箱の余りを上下に等分する。中身どおりの大きさなら余りは 0
            //   で、以前と同じ位置になる。ラベルが箱より高いときは上に揃える
            //   (はみ出しを上へ出さない)。
            let padding = scale_edges(resolve_edges_px(&style.padding), scale);
            let inner_h = (h - padding.1 - padding.3).max(0.0);
            let label_h = {
                let measured = layout.scrollable_overflow_rect.bottom - layout.padding.top;
                if measured > 0.0 {
                    measured
                } else {
                    // 測る物が無い (`compute_layout`) と measure が呼ばれず 0。
                    // 最小の大きさと同じ見積もりを使う。
                    measure_or_estimate(label, style, None).1
                }
            } * scale;
            let dy = ((inner_h - label_h) * 0.5).max(0.0);
            let mut typo = style.typography();
            if typo.align == crate::element::TextAlign::Start {
                typo.align = crate::element::TextAlign::Center;
            }
            target.commands.push(RenderCommand::Text(TextDraw {
                element_index: index,
                content: label.clone(),
                position: Point::new(abs_x + padding.0, abs_y + padding.1 + dy),
                max_width: (w - padding.0 - padding.2).max(0.0),
                max_height: (inner_h - dy).max(0.0),
                font_size: style.font_size * scale,
                color: apply_opacity(style.color, effective_opacity),
                bold: style.bold,
                monospace: style.monospace,
                font_family: style.font_family.clone(),
                max_lines,
                typo,
                color_spans: fade_spans(&style.color_spans, effective_opacity),
                highlight: fade_highlights(&style.highlight, effective_opacity),
                link_ranges: fade_links(&style.link_ranges, effective_opacity),
                rotation: style.rotation,
                // A button label is a control's caption, not prose — dragging
                // across a toolbar should never leave it highlighted. Always
                // non-selectable, regardless of the inherited flag.
                no_select: true,
                owner: owner.cloned(),
                glyph_motion: style.glyph_motion.clone(),
                vertical: false,
                backdrop,
            }));
        }
        ElementKind::Div => {}
        ElementKind::Arc(arc) => {
            // Center the arc inside the layout rect's bounding square.
            let cx = abs_x + w * 0.5;
            let cy = abs_y + h * 0.5;
            let outer_radius = (w.min(h) * 0.5).max(0.0);
            let inner_radius = (outer_radius - arc.thickness * scale).max(0.0);
            target.commands.push(RenderCommand::Ring(RingDraw {
                center: Point::new(cx, cy),
                outer_radius,
                inner_radius,
                start_angle: arc.start_angle,
                sweep_angle: arc.sweep_angle,
                value: arc.value.clamp(0.0, 1.0),
                fill_color: apply_opacity(arc.fill_color, effective_opacity),
                track_color: apply_opacity(arc.track_color, effective_opacity),
            }));
        }
        ElementKind::Polyline(pl) => {
            // Points are local to the element box; offset to absolute px.
            //
            // `normalized` なら箱に対する割合。**ここで掛ける** — `view()` の
            // 中では箱の大きさがまだ決まっていないので、アプリ側では書けない
            // (#75 の 11)。`w` / `h` は scale 済みなので、ここでは掛け直さない。
            if pl.points.len() >= 2 {
                let pts = pl
                    .points
                    .iter()
                    .map(|(px, py)| {
                        if pl.normalized {
                            Point::new(abs_x + *px * w, abs_y + *py * h)
                        } else {
                            Point::new(abs_x + *px * scale, abs_y + *py * scale)
                        }
                    })
                    .collect();
                target.commands.push(RenderCommand::Polyline(PolylineDraw {
                    points: pts,
                    width: (pl.width * scale).max(0.0),
                    color: apply_opacity(pl.color, effective_opacity),
                }));
            }
        }
        ElementKind::Path(p) => {
            emit_path(target, p, abs_x, abs_y, w, h, scale, effective_opacity);
        }
        ElementKind::Goo(g) => {
            // Shapes are local to the element box, like polyline points.
            let place = |r: &Rect| {
                Rect::new(
                    abs_x + r.origin.x * scale,
                    abs_y + r.origin.y * scale,
                    r.size.width * scale,
                    r.size.height * scale,
                )
            };
            target.commands.push(RenderCommand::Goo(GooDraw {
                a: place(&g.a),
                b: place(&g.b),
                radius_a: g.radius_a * scale,
                radius_b: g.radius_b * scale,
                smooth: g.smooth * scale,
                color: apply_opacity(g.color, effective_opacity),
                color_end: apply_opacity(g.color_end.unwrap_or(g.color), effective_opacity),
                border_width: g.border_width * scale,
                border_color: apply_opacity(g.border_color, effective_opacity),
                shadow_color: g
                    .shadow
                    .map_or(Color::TRANSPARENT, |sh| apply_opacity(sh.color, effective_opacity)),
                shadow_blur: g.shadow.map_or(0.0, |sh| sh.blur * scale),
                shadow_offset: g
                    .shadow
                    .map_or(Point::ZERO, |sh| Point::new(sh.offset.x * scale, sh.offset.y * scale)),
            }));
        }
        ElementKind::CellGrid(cg) => {
            emit_cell_grid(target, cg, style, element, index, abs_x, abs_y, scale, effective_opacity, parent_clip, backdrop);
        }
        ElementKind::Image { key, data } => {
            target.commands.push(RenderCommand::Image(ImageDraw {
                key: key.clone(),
                data: data.clone(),
                rect,
                corner_radii: scale_corners(style.corner_radius, scale)
                    .clamped_to_size(rect.size.width, rect.size.height),
                opacity: effective_opacity,
                object_fit: style.object_fit,
            }));
        }
    }

    // Register hit region if interactive. The rect is clipped against the
    // accumulated ancestor clip so a scrolled child cannot absorb clicks on
    // a sibling that sits outside the scroll container (fixed toolbars,
    // headers, neighbouring panels). Without this, hit regions use their
    // pre-clip rect and the scroll-adjusted position can extend past the
    // container bounds.
    // Probe recording happens BEFORE the clip test below: the whole point is to
    // answer "where is X" for elements the clip would otherwise erase. `rect` is
    // the pre-clip, scroll-adjusted absolute box, so the caller can convert it to
    // content space with the container's own rect + scroll offset.
    if !probes.is_empty()
        && let Some(id) = element.id.as_deref()
            && probes.contains(id) {
                probe_positions.insert(id.to_string(), rect.origin.y);
            }

    let clickable = element.on_click.is_some() || element.id.is_some() || element.drag_data.is_some();
    let hoverable = element.on_hover.is_some() || element.hover_style.is_some() || element.id.is_some() || element.tooltip.is_some() || element.drop_zone;
    // 役割やラベルだけを持つ要素 (クリックもフォーカスもしない見出し・画像の alt 等)
    // も領域として出す。 支援技術に渡すには「意味を持つものが全部並んでいる」
    // 必要があるため (issue #21)。
    let has_semantics = element.role.is_some() || element.label.is_some();
    if clickable || hoverable || element.focusable || has_semantics || element.window_drag {
        let hit_rect = match parent_clip {
            Some(clip) => match rect.intersect(&clip) {
                Some(r) => r,
                None => {
                    // Fully clipped — no part of this element is interactive.
                    // Still need to fall through so children recurse (they
                    // may be positioned differently, e.g., via their own
                    // absolute layout, though currently children inherit).
                    Rect::new(0.0, 0.0, 0.0, 0.0)
                }
            },
            None => rect,
        };
        if hit_rect.size.width > 0.0 && hit_rect.size.height > 0.0 {
            let region = HitRegion {
                rect: hit_rect,
                element_index: index,
                id: element.id.clone(),
                clickable,
                // 無効な要素はハンドラを持っていても鳴らないので、
                // 「本物の click 対象」ではない (テキスト選択の判定がこれを見る)。
                has_click_handler: element.on_click.is_some() && !disabled,
                hoverable,
                focusable: element.focusable && !disabled,
                disabled,
                tooltip: element.tooltip.clone(),
                drag_data: if disabled { None } else { element.drag_data.clone() },
                drop_zone: element.drop_zone && !disabled,
                window_drag: element.window_drag && !disabled,
                window_action: if disabled { None } else { element.window_action },
                right_click_through: element.right_click_through,
                // 無効なら、明示指定を押しのけて NotAllowed。押せないものに
                // 手のカーソルが出るのが一番紛らわしい。
                cursor: if disabled { Some(Cursor::NotAllowed) } else { element.cursor },
                role: element.role,
                label: element.label.clone(),
                heading_level: element.heading_level,
                overlay: use_overlay,
                layer,
            };
            if use_overlay {
                overlay_hit_regions.push(region);
            } else {
                hit_regions.push(region);
            }
        }
    }

    // Clip children if overflow is not Visible
    let clips = matches!(style.overflow, Overflow::Hidden | Overflow::Scroll);
    let target_list = if use_overlay { &mut *overlay_list } else { render_lists.entry(layer).or_default() };
    let own_clip: Option<Rect> = if clips {
        // Use content box (container minus padding) for clip rect.
        // `rect` は画面 px なので padding も scale してから引く。素の px を引くと、
        // 縮んだコンテナのクリップ枠だけが内側に食い込んで中身が欠ける。
        let padding_layout = resolve_edges_px(&style.padding);
        let padding = scale_edges(padding_layout, scale);
        let clip_rect = Rect::new(
            rect.origin.x + padding.0,
            rect.origin.y + padding.1,
            (rect.size.width - padding.0 - padding.2).max(0.0),
            (rect.size.height - padding.1 - padding.3).max(0.0),
        );
        // Degenerate content box (padding ate the whole container): nothing
        // inside can be visible. Cull the subtree instead of pushing a
        // zero-sized clip — downstream, a zero-sized clip rect would collide
        // with the GPU instances' `w==0||h==0 == "unclipped"` sentinel and
        // DISABLE clipping for everything inside, leaking the children over
        // the whole screen.
        if clip_rect.size.width <= 0.0 || clip_rect.size.height <= 0.0 {
            for child in &element.children {
                count_elements(child, element_counter);
            }
            // Still record the scroll measure (content extent from the taffy
            // layouts) so managed scroll state doesn't go stale.
            if style.overflow == Overflow::Scroll
                && let Some(ref id) = element.id {
                    let taffy_children = taffy.children(taffy_node).unwrap_or_default();
                    let mut content_w: f32 = 0.0;
                    let mut content_h: f32 = 0.0;
                    for &child_taffy in &taffy_children {
                        if let Ok(cl) = taffy.layout(child_taffy) {
                            content_w = content_w.max(cl.location.x + cl.size.width);
                            content_h = content_h.max(cl.location.y + cl.size.height);
                        }
                    }
                    // viewport は content と同じ**レイアウト空間**で報告する。
                    // content_* は taffy の値 (素の px)、scroll_y も素の px なので、
                    // ここだけ画面 px にすると scale 下でクランプが壊れる。
                    scroll_measures.insert(id.clone(), ScrollMeasure {
                        content_width: content_w,
                        content_height: content_h,
                        viewport_width: (layout.size.width - padding_layout.0 - padding_layout.2)
                            .max(0.0),
                        viewport_height: (layout.size.height - padding_layout.1 - padding_layout.3)
                            .max(0.0),
                        // padding に食われて中身が見えない面。帯も出ないので
                        // 掴ませない（`scroll_bars` は溢れている物だけを返すが、
                        // ここは矩形そのものが潰れている）。
                        rect: clip_rect,
                        grab: None,
                        elements: index..*element_counter,
                    });
                }
            if grouped {
                target_list.commands.push(RenderCommand::PopGroup);
            }
            return;
        }
        target_list.commands.push(RenderCommand::PushClip(clip_rect));
        Some(clip_rect)
    } else {
        None
    };
    // Clip passed to children = parent_clip ∩ own_clip. If either is None the
    // other wins; if both present, take the intersection (empty ⇒ children
    // get a zero rect and drop all their hit regions).
    let child_clip = match (parent_clip, own_clip) {
        (None, c) | (c, None) => c,
        (Some(p), Some(o)) => p.intersect(&o).or(Some(Rect::new(0.0, 0.0, 0.0, 0.0))),
    };

    // Scroll offset — shift children when overflow is Hidden or Scroll
    let clips = matches!(style.overflow, Overflow::Hidden | Overflow::Scroll);
    let child_offset_x = if clips { -style.scroll_x } else { 0.0 };
    let child_offset_y = if clips { -style.scroll_y } else { 0.0 };
    // 子から見た「いちばん近い切る入れ物のスクロール量」。切らない入れ物は
    // 素通しするので、行 → セルと入れ子にしても留まる相手は変わらない。
    let child_scroll = if clips { (style.scroll_x, style.scroll_y) } else { parent_scroll };

    // Recurse into children
    let taffy_children = taffy.children(taffy_node).unwrap_or_default();

    // For scroll containers: skip children that are entirely outside the viewport
    let is_scroll = style.overflow == Overflow::Scroll;
    let viewport_top = if is_scroll { style.scroll_y } else { 0.0 };
    let viewport_bottom = if is_scroll { style.scroll_y + h } else { f32::MAX };

    // Measure scroll container content extent (both axes).
    let mut max_child_bottom: f32 = 0.0;
    let mut max_child_right: f32 = 0.0;

    let z_order = paint_order(&element.children);
    for k in 0..element.children.len() {
        let i = z_order.as_ref().map_or(k, |o| o[k]);
        let child_elem = &element.children[i];
        if let Some(&child_taffy) = taffy_children.get(i) {
            let child_layout = taffy.layout(child_taffy).expect("Missing child layout");

            // Track content extent for scroll containers
            if is_scroll {
                let child_bottom = child_layout.location.y + child_layout.size.height;
                let child_right = child_layout.location.x + child_layout.size.width;
                if child_bottom > max_child_bottom {
                    max_child_bottom = child_bottom;
                }
                if child_right > max_child_right {
                    max_child_right = child_right;
                }

                // Cull children outside scroll viewport (vertical only;
                // horizontal culling would need symmetric info and is a rare
                // win compared to the risk of culling a wide row in a
                // horizontal scroller).
                let child_top = child_layout.location.y;
                // 留まる要素は**間引かない**。レイアウト上の位置は流れていくので、
                // ふつうに間引くと見出し行がスクロールの途中で消える。
                let sticky = child_elem.style.sticky_x || child_elem.style.sticky_y;
                if !sticky && (child_bottom < viewport_top || child_top > viewport_bottom) {
                    count_elements(child_elem, element_counter);
                    // Culled from drawing, but still locatable — that is the whole
                    // point of a probe (scroll-to-element targets off-screen rows).
                    if !probes.is_empty() {
                        record_probes(
                            taffy, child_elem, child_taffy,
                            abs_x + child_offset_x * scale, abs_y + child_offset_y * scale,
                            probes, probe_positions,
                        );
                    }
                    continue;
                }
            }

            emit_commands(
                taffy, child_elem, child_taffy,
                abs_x + child_offset_x * scale, abs_y + child_offset_y * scale,
                effective_opacity,
                render_lists, overlay_list,
                hit_regions, overlay_hit_regions, backdrops, scroll_measures, element_counter, use_overlay, layer,
                no_select, scale,
                child_clip,
                disabled,
                probes, probe_positions, anchor_positions, masks, child_scroll, owner, backdrop,
            );
        }
    }

    // ここで中身のクリップを閉じる。**帯は中身ではなく枠の装飾**なので、
    // content box (padding を引いた内側) で切ってはいけない。
    //
    // 帯は border box の右端から `BAR_INSET`(6px) 内側に描くのに、クリップは
    // content box だった。右 padding が 6px より大きいと帯の x 範囲が丸ごと
    // クリップの外に落ちて、**コマンドは出ているのに 1px も見えない**
    // ([#87](https://github.com/Mutafika/sabitori/issues/87))。業務画面の本文は
    // `px_pad(Px(28.0))` のような枠なので、素直に書くとまず当たる。横の帯も
    // 同じ形 (下 padding > 6px で消える)。
    //
    // 閉じたあとは**親のクリップ**が効く。CSS でも帯は枠の装飾で、祖先には
    // 切られるが自分の padding には切られない。
    if clips {
        let target_list = if use_overlay { &mut *overlay_list } else { render_lists.entry(layer).or_default() };
        target_list.commands.push(RenderCommand::PopClip);
    }

    // Record measured content extent for scroll containers
    if is_scroll {
        if let Some(ref id) = element.id {
            // content_* は taffy のレイアウト空間。viewport も素の px で揃える
            // (`w` / `h` は scale 済みの画面 px なので使えない)。
            scroll_measures.insert(id.clone(), ScrollMeasure {
                content_width: max_child_right,
                content_height: max_child_bottom,
                viewport_width: layout.size.width,
                viewport_height: layout.size.height,
                rect,
                grab: element.style.scrollbar_grab,
                elements: index..*element_counter,
            });
        }

        // Framework-drawn scrollbar thumb (`.scrollbar(color)`): a thin
        // rounded bar at the container's right edge, shown only while the
        // content overflows vertically. Drawn after the children (so it
        // paints over them) at *container* coords — unlike the children it
        // is NOT offset by `scroll_y`, so it stays put while content moves.
        // `style.scroll_y` here is the managed state's animated offset
        // (patched in before build), so the thumb glides with the smooth-
        // scroll spring. Indicator only: no hit region is registered, so
        // click/wheel routing is untouched.
        if let Some(thumb) = element.style.scrollbar_thumb {
            // `h` / `w` は画面 px (scale 済み)、`max_child_*` と `scroll_*` は
            // taffy の素の px。**揃えてから渡す** — 混ぜると `.scale()` を書いた
            // 面で帯の長さも位置も狂う (scale > 1 なら「溢れていない」と見なして
            // 丸ごと消える)。
            let content_h = max_child_bottom * scale;
            if content_h > h + 1.0 && h > 0.0 {
                // 寸法は `crate::scrollbar` に1つだけ置く。掴む側（ランタイム）が
                // 同じ式を読むので、ここに書き下すと**掴んだ所と摘まんだ物が
                // 食い違う**。
                let (top, thumb_h) =
                    crate::scrollbar::thumb(h, content_h, style.scroll_y * scale);
                let ty = rect.origin.y + top;
                let target = if use_overlay { &mut *overlay_list } else { render_lists.entry(layer).or_default() };
                target.commands.push(RenderCommand::Rect(RectDraw {
                    rect: Rect::new(
                        rect.origin.x + w - crate::scrollbar::BAR_INSET,
                        ty,
                        crate::scrollbar::BAR_W,
                        thumb_h,
                    ),
                    corner_radii: Corners::all(2.0),
                    fill_color: apply_opacity(thumb, effective_opacity),
                    border_color: Color::TRANSPARENT,
                    border_width: 0.0,
                    shadow_color: Color::TRANSPARENT,
                    shadow_offset: Point::ZERO,
                    shadow_blur: 0.0,
                    shadow_spread: 0.0,
                    opacity: effective_opacity,
                    gradient_angle: 0.0,
                    gradient_end_color: Color::TRANSPARENT,
                    gradient_kind: GradientKind::None,
                    grain: Grain::NONE,
                    rotation: 0.0,
                }));
            }
            // Horizontal scrollbar — mirror of the vertical one, along the
            // bottom edge, shown while content overflows horizontally (carousels
            // / timelines). Same indicator-only semantics (no hit region).
            let content_w = max_child_right * scale;
            if content_w > w + 1.0 && w > 0.0 {
                // 縦と同じ関数。軸に依らない式なので、横だけ書き下すと
                // `MIN_THUMB` を直しても横が付いてこない。
                let (left, thumb_w) =
                    crate::scrollbar::thumb(w, content_w, style.scroll_x * scale);
                let tx = rect.origin.x + left;
                let target = if use_overlay { &mut *overlay_list } else { render_lists.entry(layer).or_default() };
                target.commands.push(RenderCommand::Rect(RectDraw {
                    rect: Rect::new(
                        tx,
                        rect.origin.y + h - crate::scrollbar::BAR_INSET,
                        thumb_w,
                        crate::scrollbar::BAR_W,
                    ),
                    corner_radii: Corners::all(2.0),
                    fill_color: apply_opacity(thumb, effective_opacity),
                    border_color: Color::TRANSPARENT,
                    border_width: 0.0,
                    shadow_color: Color::TRANSPARENT,
                    shadow_offset: Point::ZERO,
                    shadow_blur: 0.0,
                    shadow_spread: 0.0,
                    opacity: effective_opacity,
                    gradient_angle: 0.0,
                    gradient_end_color: Color::TRANSPARENT,
                    gradient_kind: GradientKind::None,
                    grain: Grain::NONE,
                    rotation: 0.0,
                }));
            }
        }
    }

    if grouped {
        // マスクは中身の後に、同じ並びへ描く。当たり判定・スクロールの寸法・probe は
        // 持ち帰らない (マスクは見えも押せもしない)。番号は木の外の値を振り、本物の
        // 要素と重ねない。切り抜きはグループの中で新しく始まる。
        if let (Some(mask_node), Some(mask_el)) = (masks.get(&taffy_node), element.mask.as_deref()) {
            let target = if use_overlay { &mut *overlay_list } else { render_lists.entry(layer).or_default() };
            target.commands.push(RenderCommand::PushMask);
            let (mut hits, mut overlay_hits, mut measures) = (Vec::new(), Vec::new(), Default::default());
            let mut counter = usize::MAX / 2;
            emit_commands(
                taffy, mask_el, *mask_node,
                abs_x, abs_y, 1.0,
                render_lists, overlay_list,
                &mut hits, &mut overlay_hits, &mut Vec::new(), &mut measures, &mut counter, use_overlay, layer,
                true, scale,
                None,
                disabled,
                &Default::default(), &mut Default::default(), anchor_positions, masks, parent_scroll, owner,
                None,
            );
        }
        let target = if use_overlay { &mut *overlay_list } else { render_lists.entry(layer).or_default() };
        target.commands.push(RenderCommand::PopGroup);
    }
}

// ---------------------------------------------------------------------------
// Style conversion: Element -> Taffy
// ---------------------------------------------------------------------------

fn measure_or_estimate(
    content: &str,
    style: &ElementStyle,
    measurer: Option<&dyn TextMeasure>,
) -> (f32, f32) {
    if style.vertical {
        return crate::vertical::vertical_extent(content, style.font_size, &style.typography(), None);
    }
    if let Some(m) = measurer {
        // No width constraint here — this is only used as a min-size hint.
        // Actual wrapped sizing happens via `compute_layout_with_measure`.
        let metrics = m.measure(content, style.font_size, style.bold, style.monospace, style.font_family.as_deref(), None, style.max_lines, style.typography());
        (metrics.size.width, metrics.size.height)
    } else {
        let base = if style.monospace { 0.64 } else { 0.55 };
        let factor = if style.bold { base * 1.05 } else { base };
        let w = content.len() as f32 * style.font_size * factor;
        let h = style.font_size * 1.3;
        (w, h)
    }
}

fn convert_to_taffy_style(
    style: &ElementStyle,
    kind: &ElementKind,
    measurer: Option<&dyn TextMeasure>,
) -> TaffyStyle {
    // For text elements, provide a minimum intrinsic size based on font metrics.
    //
    // When a measurer is available the actual size comes from Taffy's
    // `compute_layout_with_measure` → `measure_text_leaf` callback, which shapes
    // text under the available width. In that case we DO NOT pre-set min_w/min_h
    // from a natural-width measurement, because that would force the parent to
    // allocate a single-line width and defeat wrapping.
    //
    // When no measurer is provided (tests, no renderer) we still fall back to
    // the character-count estimate so simple layouts remain reasonable.
    let (min_w, min_h) = match kind {
        ElementKind::Text { content } => {
            if measurer.is_some() {
                (
                    convert_dimension_lpa(style.min_width),
                    convert_dimension_lpa(style.min_height),
                )
            } else {
                let (tw, th) = measure_or_estimate(content, style, measurer);
                (
                    if style.width == Dimension::Auto && style.min_width == Dimension::Auto {
                        LengthPercentageAuto::length(tw)
                    } else {
                        convert_dimension_lpa(style.min_width)
                    },
                    if style.height == Dimension::Auto && style.min_height == Dimension::Auto {
                        LengthPercentageAuto::length(th)
                    } else {
                        convert_dimension_lpa(style.min_height)
                    },
                )
            }
        }
        ElementKind::Button { label, .. } => {
            if measurer.is_some() {
                (
                    convert_dimension_lpa(style.min_width),
                    convert_dimension_lpa(style.min_height),
                )
            } else {
                let (tw, th) = measure_or_estimate(label, style, measurer);
                let pad = resolve_edges_px(&style.padding);
                (
                    if style.width == Dimension::Auto && style.min_width == Dimension::Auto {
                        LengthPercentageAuto::length(tw + pad.0 + pad.2)
                    } else {
                        convert_dimension_lpa(style.min_width)
                    },
                    if style.height == Dimension::Auto && style.min_height == Dimension::Auto {
                        LengthPercentageAuto::length(th + pad.1 + pad.3)
                    } else {
                        convert_dimension_lpa(style.min_height)
                    },
                )
            }
        }
        // Containers get a min size of 0 rather than CSS's `auto`.
        //
        // Under `min-*: auto` a flex item refuses to shrink below its content,
        // so a `grow(1.0)` row inflates to its content's height and any child
        // sizing off it — `h_full()`, or an `overflow_scroll` pane taking the
        // row's height — resolves against the inflated number. The pane's
        // viewport then equals its content and there is nothing left to clip,
        // so scrolling silently does nothing while the layout still *looks*
        // right. The same root bites horizontally: text in a flex row won't
        // wrap, because the row won't shrink below the text's natural width.
        //
        // Setting the min on the pane itself does not help — the ancestor is
        // what inflated — so the workaround is to find the right ancestor and
        // put `min_h(0)` there, which is neither discoverable nor local. See
        // https://github.com/Mutafika/sabitori/issues/60.
        //
        // `min-*: auto` exists so browsers don't collapse text to nothing.
        // Sabitori is an application toolkit, not a browser, and its text
        // elements carry their own intrinsic minimum (the `Text` / `Button`
        // arms above), so containers gain nothing from it and pay the trap.
        // "Fits in, or gets clipped" is the honest behaviour here.
        ElementKind::Div
        | ElementKind::Image { .. }
        | ElementKind::Arc(_)
        | ElementKind::CellGrid(_)
        | ElementKind::Polyline(_)
        | ElementKind::Goo(_)
        | ElementKind::Path(_) => (
            convert_min_dimension(style.min_width),
            // 縦も横と同じ 0。taffy 0.9 までは「子コンテナに定値の `min_height`
            // があると padding のある親が膨らむ」ため縦だけ絞っていたが、
            // **0.14 で上流が直った** ([#60])。絞りを外したことで、上のコメントに
            // 書いたスクロールの穴と折り返しの穴が両方塞がる。
            //
            // [#60]: https://github.com/Mutafika/sabitori/issues/60
            convert_min_dimension(style.min_height),
        ),
    };

    TaffyStyle {
        display: match style.display {
            _ if style.hidden => taffy::Display::None,
            Display::Flex => taffy::Display::Flex,
            Display::Grid => taffy::Display::Grid,
        },
        position: match style.position {
            Position::Relative => taffy::Position::Relative,
            Position::Absolute => taffy::Position::Absolute,
        },
        flex_direction: match style.flex_direction {
            FlexDirection::Row => taffy::FlexDirection::Row,
            FlexDirection::Column => taffy::FlexDirection::Column,
            FlexDirection::RowReverse => taffy::FlexDirection::RowReverse,
            FlexDirection::ColumnReverse => taffy::FlexDirection::ColumnReverse,
        },
        flex_wrap: match style.flex_wrap {
            FlexWrap::NoWrap => taffy::FlexWrap::NoWrap,
            FlexWrap::Wrap => taffy::FlexWrap::Wrap,
            FlexWrap::WrapReverse => taffy::FlexWrap::WrapReverse,
        },
        align_items: Some(convert_align_items(style.align_items)),
        align_self: convert_align_self(style.align_self),
        justify_self: convert_align_self(style.justify_self),
        align_content: style.align_content.map(convert_align_content),
        justify_items: style.justify_items.map(convert_align_items),
        aspect_ratio: style.aspect_ratio,
        grid_template_columns: style
            .grid_template_columns
            .iter()
            // 0.14 から、テンプレートは `repeat(..)` も表せる
            // `GridTemplateComponent` の列になった。sabitori は repeat を
            // 公開していないので、1 本ずつ `Single` で包む。
            .map(|t| taffy::GridTemplateComponent::Single(convert_track(*t)))
            .collect(),
        grid_template_rows: style
            .grid_template_rows
            .iter()
            // 0.14 から、テンプレートは `repeat(..)` も表せる
            // `GridTemplateComponent` の列になった。sabitori は repeat を
            // 公開していないので、1 本ずつ `Single` で包む。
            .map(|t| taffy::GridTemplateComponent::Single(convert_track(*t)))
            .collect(),
        grid_auto_flow: match style.grid_auto_flow {
            GridAutoFlow::Row => taffy::GridAutoFlow::Row,
            GridAutoFlow::Column => taffy::GridAutoFlow::Column,
            GridAutoFlow::RowDense => taffy::GridAutoFlow::RowDense,
            GridAutoFlow::ColumnDense => taffy::GridAutoFlow::ColumnDense,
        },
        grid_column: taffy::Line {
            start: convert_placement(style.grid_column.0),
            end: convert_placement(style.grid_column.1),
        },
        grid_row: taffy::Line {
            start: convert_placement(style.grid_row.0),
            end: convert_placement(style.grid_row.1),
        },
        justify_content: Some(match style.justify_content {
            JustifyContent::Start => taffy::JustifyContent::FLEX_START,
            JustifyContent::End => taffy::JustifyContent::FLEX_END,
            JustifyContent::Center => taffy::JustifyContent::CENTER,
            JustifyContent::SpaceBetween => taffy::JustifyContent::SPACE_BETWEEN,
            JustifyContent::SpaceAround => taffy::JustifyContent::SPACE_AROUND,
            JustifyContent::SpaceEvenly => taffy::JustifyContent::SPACE_EVENLY,
        }),
        flex_grow: style.flex_grow,
        flex_shrink: style.flex_shrink,
        flex_basis: convert_dimension(style.flex_basis),
        gap: TaffySize {
            width: LengthPercentage::length(style.gap),
            height: LengthPercentage::length(style.gap),
        },
        size: TaffySize {
            width: convert_dimension(style.width),
            height: convert_dimension(style.height),
        },
        min_size: TaffySize {
            width: min_w,
            height: min_h,
        },
        max_size: TaffySize {
            width: convert_dimension_lpa(style.max_width),
            height: convert_dimension_lpa(style.max_height),
        },
        padding: taffy::Rect {
            top: convert_lp(style.padding.top),
            right: convert_lp(style.padding.right),
            bottom: convert_lp(style.padding.bottom),
            left: convert_lp(style.padding.left),
        },
        margin: taffy::Rect {
            top: convert_lpa(style.margin.top),
            right: convert_lpa(style.margin.right),
            bottom: convert_lpa(style.margin.bottom),
            left: convert_lpa(style.margin.left),
        },
        inset: taffy::Rect {
            top: convert_lpa(style.inset_top),
            right: convert_lpa(style.inset_right),
            bottom: convert_lpa(style.inset_bottom),
            left: convert_lpa(style.inset_left),
        },
        overflow: taffy::Point {
            x: match style.overflow {
                Overflow::Visible => taffy::Overflow::Visible,
                Overflow::Hidden => taffy::Overflow::Hidden,
                Overflow::Scroll => taffy::Overflow::Scroll,
            },
            y: match style.overflow {
                Overflow::Visible => taffy::Overflow::Visible,
                Overflow::Hidden => taffy::Overflow::Hidden,
                Overflow::Scroll => taffy::Overflow::Scroll,
            },
        },
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn convert_align_items(a: AlignItems) -> taffy::AlignItems {
    match a {
        AlignItems::Stretch => taffy::AlignItems::STRETCH,
        AlignItems::Start => taffy::AlignItems::FLEX_START,
        AlignItems::End => taffy::AlignItems::FLEX_END,
        AlignItems::Center => taffy::AlignItems::CENTER,
        AlignItems::Baseline => taffy::AlignItems::BASELINE,
    }
}

/// `Auto` は「親に従う」なので taffy には `None` を渡す — ここで
/// `Stretch` を渡してしまうと、 親が `items_center()` でも子が全部伸びる。
fn convert_align_self(a: AlignSelf) -> Option<taffy::AlignSelf> {
    match a {
        AlignSelf::Auto => None,
        AlignSelf::Stretch => Some(taffy::AlignSelf::STRETCH),
        AlignSelf::Start => Some(taffy::AlignSelf::FLEX_START),
        AlignSelf::End => Some(taffy::AlignSelf::FLEX_END),
        AlignSelf::Center => Some(taffy::AlignSelf::CENTER),
        AlignSelf::Baseline => Some(taffy::AlignSelf::BASELINE),
    }
}

fn convert_align_content(a: AlignContent) -> taffy::AlignContent {
    match a {
        AlignContent::Start => taffy::AlignContent::FLEX_START,
        AlignContent::End => taffy::AlignContent::FLEX_END,
        AlignContent::Center => taffy::AlignContent::CENTER,
        AlignContent::Stretch => taffy::AlignContent::STRETCH,
        AlignContent::SpaceBetween => taffy::AlignContent::SPACE_BETWEEN,
        AlignContent::SpaceAround => taffy::AlignContent::SPACE_AROUND,
        AlignContent::SpaceEvenly => taffy::AlignContent::SPACE_EVENLY,
    }
}

/// [`Track`] を taffy の `minmax(min, max)` へ。
///
/// `Fr` は**上限にしか置けない** — taffy の `MinTrackSizingFunction` に
/// `Fraction` が無いのは CSS の制約そのままで、 下限に `fr` は書けない。
/// [`Track::fr`] は下限を `Auto` にするので素直に書けばここは通らないが、
/// `TrackSize` を直に組めば通り得るので `Auto` に落として吸収する。
fn convert_track(t: Track) -> taffy::TrackSizingFunction {
    taffy::MinMax {
        min: match t.min {
            TrackSize::Px(v) => taffy::MinTrackSizingFunction::length(v),
            TrackSize::Pct(v) => {
                taffy::MinTrackSizingFunction::percent(v / 100.0)
            }
            TrackSize::Fr(_) | TrackSize::Auto => taffy::MinTrackSizingFunction::AUTO,
            TrackSize::MinContent => taffy::MinTrackSizingFunction::MIN_CONTENT,
            TrackSize::MaxContent => taffy::MinTrackSizingFunction::MAX_CONTENT,
        },
        max: match t.max {
            TrackSize::Px(v) => taffy::MaxTrackSizingFunction::length(v),
            TrackSize::Pct(v) => {
                taffy::MaxTrackSizingFunction::percent(v / 100.0)
            }
            TrackSize::Fr(v) => taffy::MaxTrackSizingFunction::fr(v),
            TrackSize::Auto => taffy::MaxTrackSizingFunction::AUTO,
            TrackSize::MinContent => taffy::MaxTrackSizingFunction::MIN_CONTENT,
            TrackSize::MaxContent => taffy::MaxTrackSizingFunction::MAX_CONTENT,
        },
    }
}

fn convert_placement(p: GridPlacement) -> taffy::GridPlacement {
    match p {
        GridPlacement::Auto => taffy::GridPlacement::Auto,
        GridPlacement::Line(i) => taffy::style_helpers::line(i),
        GridPlacement::Span(n) => taffy::style_helpers::span(n),
    }
}

fn convert_dimension(d: Dimension) -> taffy::Dimension {
    match d {
        Dimension::Auto => taffy::Dimension::AUTO,
        Dimension::Px(v) => taffy::Dimension::length(v),
        Dimension::Percent(v) => taffy::Dimension::percent(v / 100.0),
    }
}

/// Like [`convert_dimension`], but resolves an unset (`Auto`) minimum to `0`
/// instead of CSS's automatic minimum size. Used for container min-sizes — see
/// the comment at the `Div` arm of `convert_to_taffy_style` for why.
fn convert_dimension_lpa(d: Dimension) -> LengthPercentageAuto {
    match d {
        Dimension::Auto => LengthPercentageAuto::AUTO,
        Dimension::Px(v) => LengthPercentageAuto::length(v),
        Dimension::Percent(v) => LengthPercentageAuto::percent(v / 100.0),
    }
}

fn convert_min_dimension(d: Dimension) -> LengthPercentageAuto {
    match d {
        Dimension::Auto => LengthPercentageAuto::length(0.0),
        other => convert_dimension_lpa(other),
    }
}

fn convert_lp(d: Dimension) -> LengthPercentage {
    match d {
        Dimension::Px(v) => LengthPercentage::length(v),
        Dimension::Percent(v) => LengthPercentage::percent(v / 100.0),
        Dimension::Auto => LengthPercentage::length(0.0),
    }
}

fn convert_lpa(d: Dimension) -> LengthPercentageAuto {
    match d {
        Dimension::Auto => LengthPercentageAuto::AUTO,
        Dimension::Px(v) => LengthPercentageAuto::length(v),
        Dimension::Percent(v) => LengthPercentageAuto::percent(v / 100.0),
    }
}

/// Resolve EdgeDimensions to (left, top, right, bottom) pixel values.
/// Auto is treated as 0.
fn resolve_edges_px(
    edges: &crate::element::EdgeDimensions,
) -> (f32, f32, f32, f32) {
    (
        dim_to_px(edges.left),
        dim_to_px(edges.top),
        dim_to_px(edges.right),
        dim_to_px(edges.bottom),
    )
}

/// 4 辺の px を一様に scale する。`resolve_edges_px` の戻り値 (left, top, right,
/// bottom) をそのまま受ける。
fn scale_edges(e: (f32, f32, f32, f32), scale: f32) -> (f32, f32, f32, f32) {
    (e.0 * scale, e.1 * scale, e.2 * scale, e.3 * scale)
}

/// 角丸半径を一様に scale する。箱だけ縮んで角丸が据え置きだと、小さい箱ほど
/// 丸が効きすぎて別の形に見える。
fn scale_corners(c: Corners<f32>, scale: f32) -> Corners<f32> {
    Corners {
        top_left: c.top_left * scale,
        top_right: c.top_right * scale,
        bottom_right: c.bottom_right * scale,
        bottom_left: c.bottom_left * scale,
    }
}

fn dim_to_px(d: Dimension) -> f32 {
    match d {
        Dimension::Px(v) => v,
        _ => 0.0,
    }
}

/// 箱をグラデーションで塗るか。角度 0 は「グラデーション無し」(rect.wgsl と同じ判定)。
pub(crate) fn has_gradient(style: &ElementStyle) -> bool {
    let shaped = match style.gradient_kind {
        GradientKind::None => style.gradient_angle.abs() > 0.001,
        GradientKind::Linear | GradientKind::Radial { .. } => true,
    };
    shaped && style.gradient_end.a > 0.0
}

/// 子が見る地の色 ([`TextDraw::backdrop`]、#165)。親の地の上に自分の背景を重ねる。
///
/// 不透明な背景ならその色。半透明なら親の地と混ぜる (GPU と同じく光の量で)。
///
/// 親の地が分からない半透明は、半分より濃ければ自分の色を地とみなす — 見えている
/// 地の大半はこの色だから (透ける窓の地の色を壁紙の上に敷いた端末など)。薄い
/// 半透明と、場所で色が変わるグラデーションは分からない (`None`)。
pub(crate) fn backdrop_under(parent: Option<Color>, fill: Color, has_gradient: bool) -> Option<Color> {
    if has_gradient {
        return None;
    }
    if fill.a <= 0.0 {
        return parent;
    }
    if fill.a >= 1.0 {
        return Some(fill);
    }
    match parent {
        Some(p) => Some(fill.over(p)),
        None if fill.a >= 0.5 => Some(fill.with_alpha(1.0)),
        None => None,
    }
}

fn apply_opacity(color: Color, opacity: f32) -> Color {
    if opacity >= 1.0 {
        color
    } else {
        // 掛けるのは alpha だけ。CPU 側の色は**前乗算しない** (straight) と
        // 決めてあり、rgb に alpha を掛けるのはシェーダの 1 か所だけ
        // (rect / arc / line / glyph / image すべて)。
        //
        // 以前はシェーダが自分の alpha を rgb に掛けていなかったので、ここで
        // rgb にも opacity を掛けて「白く光る」のを抑えていた。その結果
        // `with_alpha(0.15)` の色は加算合成のように白飛びし、opacity は
        // rect で a に二重 (op²)、text で rgb に二重に効いていた。
        color.with_alpha(color.a * opacity)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::{button, div, text, Px};

    /// 回す要素は、自分の塗りから子の最後までを PushGroup / PopGroup で囲む。後の
    /// 兄弟は囲みの外。余白で中身が潰れて途中で抜ける入れ物でも、閉じ忘れない。
    #[test]
    fn rotate_wraps_the_element_and_its_children_in_a_group() {
        let kinds = |root: Element| -> Vec<&'static str> {
            build_tree(&root, 200.0, 200.0)
                .render_list
                .commands
                .iter()
                .filter_map(|c| match c {
                    RenderCommand::Rect(_) => Some("rect"),
                    RenderCommand::PushGroup(_) => Some("push"),
                    RenderCommand::PopGroup => Some("pop"),
                    _ => None,
                })
                .collect()
        };
        let turned = div()
            .w(Px(50.0))
            .h(Px(50.0))
            .bg(Color::WHITE)
            .rotate(0.5)
            .child(div().w(Px(10.0)).h(Px(10.0)).bg(Color::BLACK));
        let after = div().w(Px(10.0)).h(Px(10.0)).bg(Color::BLACK);
        assert_eq!(kinds(div().child(turned).child(after)), ["push", "rect", "rect", "pop", "rect"]);

        // padding が箱を食い尽くす切り抜きの入れ物は、子を描かずに抜ける。
        let squeezed = div()
            .w(Px(20.0))
            .h(Px(20.0))
            .p(Px(10.0))
            .overflow_hidden()
            .bg(Color::WHITE)
            .rotate(0.5)
            .child(div().w(Px(10.0)).h(Px(10.0)).bg(Color::BLACK));
        assert_eq!(kinds(div().child(squeezed)), ["push", "rect", "pop"]);
    }

    /// マスクは中身の後に `PushMask` を挟んで描き、中身としては描かない。子に混ぜない
    /// ので、要素の大きさ (文字なら字の大きさ) も、後ろの要素の番号も変わらない。
    #[test]
    fn a_mask_is_drawn_after_the_content_and_changes_nothing_else() {
        let masked = div()
            .w(Px(50.0))
            .h(Px(50.0))
            .bg(Color::WHITE)
            .mask(div().w(Px(20.0)).h(Px(20.0)).bg(Color::BLACK))
            .child(div().w(Px(10.0)).h(Px(10.0)).bg(Color::BLACK));
        let b = build_tree(&div().child(masked).child(text("after")), 200.0, 200.0);
        let kinds: Vec<&str> = b
            .render_list
            .commands
            .iter()
            .filter_map(|c| match c {
                RenderCommand::Rect(_) => Some("rect"),
                RenderCommand::PushGroup(_) => Some("push"),
                RenderCommand::PushMask => Some("mask"),
                RenderCommand::PopGroup => Some("pop"),
                RenderCommand::Text(_) => Some("text"),
                _ => None,
            })
            .collect();
        assert_eq!(kinds, ["push", "rect", "rect", "mask", "rect", "pop", "text"]);
        let after = |b: &BuildResult| {
            b.render_list.commands.iter().find_map(|c| match c {
                RenderCommand::Text(t) => Some(t.element_index),
                _ => None,
            })
        };
        let plain = div()
            .w(Px(50.0))
            .h(Px(50.0))
            .bg(Color::WHITE)
            .child(div().w(Px(10.0)).h(Px(10.0)).bg(Color::BLACK));
        let plain = build_tree(&div().child(plain).child(text("after")), 200.0, 200.0);
        assert_eq!(after(&b), after(&plain), "マスクで後ろの番号がずれた");

        // 文字に付けても、文字は字の大きさのまま描かれる (子にすると葉でなくなり 0 になる)。
        let t = build_tree(&div().child(text("Hello").mask(div().w(Px(10.0)).h(Px(10.0)))), 200.0, 200.0);
        let drawn = t.render_list.commands.iter().any(|c| matches!(c, RenderCommand::Text(d) if &*d.content == "Hello"));
        assert!(drawn, "マスクを付けた文字が消えた");
    }

    /// 要素の不透明度は、字ごとの色・検索のハイライト・リンクの色にも掛かる。掛からないと、
    /// 薄くした要素の中で色を変えた字だけ濃く残る。
    #[test]
    fn opacity_reaches_span_highlight_and_link_colours() {
        use crate::element::{HighlightSpec, LinkRange};
        let t = text("abcdef")
            .color_spans([(0..2, Color::from_hex("#ff0000"))])
            .highlight(HighlightSpec { ranges: vec![(2, 4)], color: Color::from_hex("#ffd400"), ..Default::default() })
            .link_ranges(vec![LinkRange { start: 4, end: 6, id: "l".into(), tooltip: None, color: Color::from_hex("#0000ff") }])
            .opacity(0.5);
        let b = build_tree(&div().child(t), 200.0, 50.0);
        let d = b.render_list.commands.iter().find_map(|c| match c {
            RenderCommand::Text(d) => Some(d.clone()),
            _ => None,
        });
        let d = d.expect("文字が無い");
        let half = |c: Color| (c.a - 0.5).abs() < 1e-4;
        assert!(half(d.color_spans.as_ref().unwrap()[0].color), "字ごとの色が薄くなっていない");
        assert!(half(d.highlight[0].color), "ハイライトが薄くなっていない");
        assert!(half(d.link_ranges.as_ref().unwrap()[0].color), "リンクの色が薄くなっていない");
    }

    /// 途中まで描く線の描き始め (ほぼ 0) は何も描かない。長さ 0 に近い線を出すと、
    /// 端の丸だけが点として残る。
    #[test]
    fn a_barely_started_trim_draws_nothing() {
        let lines = |end: f32| {
            let p = crate::element::path().move_to(0.0, 0.0).line_to(100.0, 0.0).stroke(Color::BLACK, 6.0).trim(0.0, end);
            build_tree(&div().w(Px(200.0)).h(Px(50.0)).child(p.w(Px(100.0)).h(Px(10.0))), 200.0, 50.0)
                .render_list
                .commands
                .iter()
                .filter(|c| matches!(c, RenderCommand::Polyline(_)))
                .count()
        };
        assert_eq!(lines(0.001), 0, "描き始めに点が残る");
        assert_eq!(lines(0.5), 1);
    }

    /// 縦書きの文字の箱は、字数と升目で決まる (列の送り × (列 - 1) + 字の幅, 字数 × 字の高さ)。
    #[test]
    fn vertical_text_measures_by_columns() {
        let b = build_tree(&div().child(text("あい\nう").vertical().font_size(40.0)), 400.0, 400.0);
        let r = b.render_list.commands.iter().find_map(|c| match c {
            RenderCommand::Text(t) => Some((t.max_width, t.max_height, t.vertical)),
            _ => None,
        });
        assert_eq!(r, Some((104.0, 80.0, true)));
    }

    /// 開始色が透明なグラデーション (透明 → 黒のスクリム) も描く。`bg` は
    /// 開始色でしかないので、その透明さで捨てると終わりの不透明な側まで消える。
    #[test]
    fn gradient_from_transparent_is_drawn() {
        let rects = |el: Element| -> Vec<RectDraw> {
            let b = build_tree(&div().w(Px(100.0)).h(Px(100.0)).child(el), 100.0, 100.0);
            b.render_list
                .commands
                .iter()
                .filter_map(|c| match c {
                    RenderCommand::Rect(r) => Some(*r),
                    _ => None,
                })
                .collect()
        };
        let scrim = div()
            .w(Px(100.0))
            .h(Px(100.0))
            .gradient(Color::TRANSPARENT, Color::BLACK, std::f32::consts::FRAC_PI_2);
        let drawn = rects(scrim);
        assert_eq!(drawn.len(), 1, "スクリムが描画対象から落ちている");
        assert_eq!(drawn[0].gradient_end_color, Color::BLACK);

        // 終わりも透明なら、描く物は無い (今まで通り捨てる)。
        let invisible = div()
            .w(Px(100.0))
            .h(Px(100.0))
            .gradient(Color::TRANSPARENT, Color::TRANSPARENT, std::f32::consts::FRAC_PI_2);
        assert!(rects(invisible).is_empty());
        // 角度 0 はグラデーション無し。透明な塗りだけなら描かない。
        assert!(rects(div().w(Px(100.0)).h(Px(100.0)).bg(Color::TRANSPARENT)).is_empty());
    }

    /// Marker color identifying the scrolled rows in the clip-leak tests.
    const ROW_COLOR: Color = Color::new(0.12, 0.34, 0.56, 1.0);

    /// bamiri の dock_panel 形そのまま:
    /// 固定 root → menu/toolbar → flex_1 の middle row →
    /// `w(Px).h_full()` パネル → タイトルバー + flex_1 padded column(body)
    /// → 兄弟数個 + `flex_1().scroll(id)` リスト(大量の行)。
    /// `sibling_h` で兄弟の高さを変え、スクロールリストの flex 割当てを
    /// 健全(>0)/ゼロに振り分ける。
    fn dock_panel_tree(sibling_h: f32, row_count: usize) -> Element {
        let mut rows = Vec::new();
        for i in 0..row_count {
            rows.push(
                div()
                    .id(format!("row-{i}"))
                    .w_full()
                    .h(Px(24.0))
                    .bg(ROW_COLOR),
            );
        }
        let mut body: Vec<Element> = Vec::new();
        for _ in 0..7 {
            body.push(div().w_full().h(Px(sibling_h)).bg(Color::BLACK));
        }
        body.push(
            div()
                .scroll("scroll-list")
                .w_full()
                .flex_1()
                .flex_col()
                .children(rows),
        );
        let panel = div()
            .id("panel")
            .w(Px(260.0))
            .h_full()
            .flex_col()
            .children([
                div().w_full().h(Px(28.0)).bg(Color::BLACK), // title bar
                div()
                    .w_full()
                    .flex_1()
                    .p(Px(8.0))
                    .gap(6.0)
                    .flex_col()
                    .children(body),
            ]);
        let middle = div()
            .w_full()
            .flex_1()
            .flex_row()
            .child(div().flex_1()) // transparent viewport
            .child(panel);
        div()
            .w(Px(800.0))
            .h(Px(600.0))
            .flex_col()
            .children([
                div().w_full().h(Px(28.0)).bg(Color::BLACK), // menu bar
                div().w_full().h(Px(40.0)).bg(Color::BLACK), // toolbar
                middle,
                div().w_full().h(Px(28.0)).bg(Color::BLACK), // snap toolbar
                div().w_full().h(Px(34.0)).bg(Color::BLACK), // command row
            ])
    }

    /// Walk a render list the way the GPU bridge does: maintain the running
    /// clip-stack intersection and return `(active_clip, rect)` for every
    /// Rect command. Also asserts no PushClip command is degenerate — a
    /// zero-sized clip rect collides with the GPU `w==0||h==0 == unclipped`
    /// sentinel and would disable clipping entirely.
    fn rects_with_active_clip(list: &RenderList) -> Vec<(Option<Rect>, RectDraw)> {
        let mut clip_stack: Vec<Rect> = Vec::new();
        let mut out = Vec::new();
        for cmd in &list.commands {
            match cmd {
                RenderCommand::PushClip(r) => {
                    assert!(
                        r.size.width > 0.0 && r.size.height > 0.0,
                        "degenerate PushClip emitted: {r:?} — collides with the \
                         GPU zero-size 'unclipped' sentinel"
                    );
                    let merged = match clip_stack.last() {
                        Some(p) => p.intersect(r).unwrap_or(Rect::new(
                            r.origin.x, r.origin.y, 0.0, 0.0,
                        )),
                        None => *r,
                    };
                    clip_stack.push(merged);
                }
                RenderCommand::PopClip => {
                    clip_stack.pop();
                }
                RenderCommand::Rect(d) => {
                    out.push((clip_stack.last().copied(), *d));
                }
                _ => {}
            }
        }
        out
    }

    /// 健全な形(兄弟が小さく、スクロールリストに正の高さが残る)では、
    /// 行は必ずスクロールコンテナの layout rect 以下の clip を持ち、
    /// コンテナ下端より下の行は cull されること。
    #[test]
    fn nested_flex_scroll_rows_clipped_to_container() {
        let root = dock_panel_tree(20.0, 100);
        let result = build_tree(&root, 800.0, 600.0);

        let m = result
            .scroll_measures
            .get("scroll-list")
            .expect("scroll container must be measured");
        assert!(m.viewport_height > 0.0, "viewport must have height");
        assert!(
            m.content_height > m.viewport_height,
            "rows must overflow the viewport"
        );

        let rows: Vec<_> = rects_with_active_clip(&result.render_list)
            .into_iter()
            .filter(|(_, d)| d.fill_color == ROW_COLOR)
            .collect();
        assert!(!rows.is_empty(), "some rows must render");
        assert!(
            rows.len() < 100,
            "rows below the container bottom must be culled, got {}",
            rows.len()
        );
        for (clip, d) in &rows {
            let c = clip.expect("every scrolled row must carry an active clip");
            assert!(
                c.size.height <= m.viewport_height + 0.5,
                "row clip height {} exceeds scroll viewport {}",
                c.size.height,
                m.viewport_height
            );
            assert!(
                c.origin.y + c.size.height <= 600.0 + 0.5,
                "row clip extends past the window bottom: {c:?}"
            );
            // Rows laid out entirely below the clip bottom must not be
            // emitted at all.
            assert!(
                d.rect.origin.y <= c.origin.y + c.size.height + 0.5,
                "row at y={} is fully below the clip bottom {} but was emitted",
                d.rect.origin.y,
                c.origin.y + c.size.height
            );
        }
    }

    /// バグ再現: 兄弟が大きく flex_1 スクロールリストが高さ 0 に潰れた場合。
    /// 修正前は zero-size 早期 return が PushClip を一切積まずに子へ再帰し、
    /// 数百行が画面全体に clip 無しで漏れていた(bamiri で観測されたリーク)。
    /// 高さ 0 のスクロールコンテナは「何も表示しない」が正しい。
    #[test]
    fn zero_height_scroll_container_culls_rows_instead_of_leaking() {
        let root = dock_panel_tree(70.0, 100);
        let result = build_tree(&root, 800.0, 600.0);

        let rows: Vec<_> = rects_with_active_clip(&result.render_list)
            .into_iter()
            .filter(|(_, d)| d.fill_color == ROW_COLOR)
            .collect();
        for (clip, d) in &rows {
            let c = clip.unwrap_or_else(|| {
                panic!(
                    "row at y={} emitted WITHOUT an active clip — scroll \
                     container leak (rows bleed over the whole screen)",
                    d.rect.origin.y
                )
            });
            assert!(
                c.size.width > 0.0 && c.size.height > 0.0,
                "row carries a degenerate clip {c:?} — the GPU sentinel would \
                 disable clipping for it"
            );
        }
        // No row may extend below the window bottom (unclipped overflow).
        for (clip, d) in &rows {
            let c = clip.unwrap();
            let visible_bottom =
                (d.rect.origin.y + d.rect.size.height).min(c.origin.y + c.size.height);
            assert!(
                visible_bottom <= 600.0 + 0.5,
                "row visibly extends past the window bottom: rect={:?} clip={:?}",
                d.rect,
                c
            );
        }
    }

    /// padding がコンテナを食い潰して content box が高さ 0 になった clip
    /// コンテナも、子を漏らさず cull すること(zero-size sentinel 衝突の別経路)。
    #[test]
    fn degenerate_padded_clip_culls_children() {
        let root = div()
            .w(Px(200.0))
            .h(Px(10.0))
            .p(Px(8.0)) // 8+8 > 10 → content box height 0
            .overflow_hidden()
            .child(div().w(Px(100.0)).h(Px(100.0)).bg(ROW_COLOR));
        let result = build_tree(&root, 800.0, 600.0);
        let rows: Vec<_> = rects_with_active_clip(&result.render_list)
            .into_iter()
            .filter(|(_, d)| d.fill_color == ROW_COLOR)
            .collect();
        assert!(
            rows.is_empty(),
            "children of a zero-area clip container must be culled, got {} leaked",
            rows.len()
        );
    }

    // A fixed-height overflow_scroll box must measure content_height from its
    // children's natural size, NOT cap it to the viewport. This regressed when
    // the scroll box was a default (flex-row) div: align-items:stretch pinned
    // the single child to the viewport height so content could never overflow.
    // A flex_col scroll box measures real content (here 10×50px = 500px > 300px
    // viewport). Explicit child heights → no text measurer needed.
    #[test]
    fn flex_col_scroll_box_measures_content_above_viewport() {
        let mut log = div().flex_col().gap(8.0).w_full().p(Px(10.0));
        for _ in 0..10 {
            log = log.child(div().w_full().h(Px(50.0)).bg(Color::WHITE));
        }
        let root = div()
            .scroll("transcript")
            .flex_col()
            .w(Px(400.0))
            .h(Px(300.0))
            .child(log);

        let result = build_tree(&root, 800.0, 600.0);
        let m = result.scroll_measures.get("transcript").expect("measured");
        let max_scroll = (m.content_height - m.viewport_height).max(0.0);
        assert!(
            max_scroll > 0.0,
            "scrollable content must exceed viewport: content={} viewport={}",
            m.content_height, m.viewport_height
        );
    }

    // BUGS.md「flex_1().overflow_scroll() 単独だと scroll がロックされる」の再現テスト。
    // 明示の Px 高さ無しで、 flex_1 が割り当てた残り高さが viewport_height として
    // 測定され、 子の合計がそれを超えて content_height に記録されること。
    #[test]
    fn flex_grow_scroll_box_measures_viewport_and_content() {
        let mut items = Vec::new();
        for _ in 0..50 {
            items.push(div().w_full().h(Px(40.0)).bg(Color::WHITE));
        }
        let root = div()
            .w(Px(400.0))
            .h(Px(600.0))
            .flex_col()
            .children([
                div().w_full().h(Px(100.0)).bg(Color::BLACK), // header
                div()
                    .scroll("body-scroll")
                    .flex_1()
                    .flex_col()
                    .children(items),
            ]);

        let result = build_tree(&root, 400.0, 600.0);
        let m = result.scroll_measures.get("body-scroll").expect("measured");
        assert!(
            (m.viewport_height - 500.0).abs() < 1.0,
            "flex_1 viewport should be 600-100=500, got {}",
            m.viewport_height
        );
        assert!(
            m.content_height > 1990.0,
            "content should be 50*40=2000, got {}",
            m.content_height
        );
    }

    // BUGS.md の報告そのままの形: flex_1 ラッパーの中に header + flex_1 スクロール。
    // ラッパー側も basis-auto だと content 高さで膨らみ、 全体が連鎖的に壊れていた。
    #[test]
    fn nested_flex_grow_scroll_box_matches_bugs_md_shape() {
        let mut items = Vec::new();
        for _ in 0..70 {
            items.push(div().w_full().h(Px(40.0)).bg(Color::WHITE));
        }
        let root = div()
            .w(Px(800.0))
            .h(Px(600.0))
            .flex_col()
            .child(
                div().flex_1().flex_col().children([
                    div().w_full().h(Px(48.0)).bg(Color::BLACK), // header
                    div().w_full().h(Px(1.0)).bg(Color::WHITE),  // hsep
                    div()
                        .scroll("article-scroll")
                        .flex_1()
                        .flex_col()
                        .children(items),
                ]),
            );

        let result = build_tree(&root, 800.0, 600.0);
        let m = result.scroll_measures.get("article-scroll").expect("measured");
        let expected_viewport = 600.0 - 48.0 - 1.0;
        assert!(
            (m.viewport_height - expected_viewport).abs() < 1.0,
            "viewport should be {expected_viewport}, got {}",
            m.viewport_height
        );
        let max_scroll = (m.content_height - m.viewport_height).max(0.0);
        assert!(
            max_scroll > 2000.0,
            "70*40=2800 content in {expected_viewport} viewport must scroll, max_scroll={max_scroll}"
        );
    }

    #[test]
    fn empty_div_produces_no_commands() {
        let root = div();
        let result = build_tree(&root, 800.0, 600.0);
        // An empty transparent div has no visual content
        assert_eq!(result.render_list.rect_count(), 0);
        assert_eq!(result.render_list.text_count(), 0);
    }

    #[test]
    fn colored_div_produces_rect() {
        let root = div()
            .w(Px(100.0))
            .h(Px(50.0))
            .bg(Color::WHITE);

        let result = build_tree(&root, 800.0, 600.0);
        assert_eq!(result.render_list.rect_count(), 1);

        let rect_cmd = result.render_list.rects().next().unwrap();
        assert!((rect_cmd.rect.size.width - 100.0).abs() < 0.1);
        assert!((rect_cmd.rect.size.height - 50.0).abs() < 0.1);
    }

    #[test]
    fn text_produces_text_command() {
        let root = text("Hello world").font_size(20.0).color(Color::WHITE);
        let result = build_tree(&root, 800.0, 600.0);
        assert_eq!(result.render_list.text_count(), 1);

        let text_cmd = result.render_list.texts().next().unwrap();
        assert_eq!(&*text_cmd.content, "Hello world");
        assert!((text_cmd.font_size - 20.0).abs() < 0.01);
        assert!(!text_cmd.no_select, "既定は選択可能のまま");
    }

    /// 文字は、id の付いたいちばん近い祖先 (自分を含む) の id を持つ (#107)。
    /// 選択範囲をアプリへ渡すとき「どの段落か」になる。
    #[test]
    fn text_carries_the_id_of_its_nearest_identified_ancestor() {
        let root = div().flex_col().children([
            div().id("art@第709条").flex_col().children([
                text("故意又は過失によって"),
                div().child(text("他人の権利を侵害した者は")),
                text("これによって生じた損害を賠償する").id("tail"),
            ]),
            text("id の無い所"),
        ]);
        let result = build_tree(&root, 800.0, 600.0);
        let owners: Vec<_> = result
            .render_list
            .texts()
            .map(|t| (t.content.chars().take(4).collect::<String>(), t.owner.as_deref().map(str::to_owned)))
            .collect();
        assert_eq!(
            owners,
            [
                ("故意又は".to_string(), Some("art@第709条".to_string())),
                ("他人の権".to_string(), Some("art@第709条".to_string())),
                ("これによ".to_string(), Some("tail".to_string())),
                ("id の".to_string(), None),
            ]
        );
    }

    /// `.no_select()` は CSS の `user-select` と同じく subtree に継承する。
    /// 継承しないと「パネル配下の全 text に付けて回る」になり、実際 consumer 側は
    /// 毎フレーム木を書き換える羽目になっていた。
    #[test]
    fn no_select_inherits_to_the_whole_subtree() {
        let root = div().no_select().children([
            text("chrome"),
            div().children([text("nested chrome")]),
        ]);
        let result = build_tree(&root, 800.0, 600.0);
        let texts: Vec<_> = result.render_list.texts().collect();
        assert_eq!(texts.len(), 2);
        assert!(texts.iter().all(|t| t.no_select), "子孫まで全部 no_select");
    }

    /// 兄弟には漏れない — 本文は選択できたまま、chrome だけ切れる、が要件。
    #[test]
    fn no_select_does_not_leak_to_siblings() {
        let root = div().children([
            div().no_select().children([text("sidebar")]),
            div().children([text("prose")]),
        ]);
        let result = build_tree(&root, 800.0, 600.0);
        let texts: Vec<_> = result.render_list.texts().collect();
        assert_eq!(texts.len(), 2);
        assert!(texts[0].no_select, "sidebar");
        assert!(!texts[1].no_select, "prose は選択可能のまま");
    }

    // -----------------------------------------------------------------
    // hover / active の畳み込み (#3)
    // -----------------------------------------------------------------

    fn folded(mut el: Element, hovered: Option<&str>, pressed: Option<&str>) -> Element {
        crate::element::apply_state_styles(
            &mut el,
            &hovered.map(str::to_string),
            &pressed.map(str::to_string),
        );
        el
    }

    /// 本題の回帰: `.active()` が畳まれること。押下状態を追う所が無かった頃は、
    /// この style は誰にも読まれずに捨てられていた。
    #[test]
    fn active_style_is_folded_while_pressed() {
        let el = || div().id("save").bg(Color::BLACK).active(|s| s.scale(0.95));

        assert_eq!(folded(el(), None, None).style.scale, 1.0, "素のときは素通し");
        assert_eq!(folded(el(), None, Some("save")).style.scale, 0.95);
        assert_eq!(folded(el(), None, Some("other")).style.scale, 1.0, "他人の押下では効かない");
    }

    /// 押下は hover に勝つ (`NodeStyle::effective_style` と同じ規約)。
    #[test]
    fn active_wins_over_hover() {
        let el = div()
            .id("b")
            .hover(|s| s.scale(1.1).bg(Color::WHITE))
            .active(|s| s.scale(0.95));
        let out = folded(el, Some("b"), Some("b"));

        assert_eq!(out.style.scale, 0.95, "押下中は active の値");
        assert_eq!(
            out.style.background, Color::WHITE,
            "active が触っていないフィールドは hover の値が残る"
        );
    }

    /// transitions を持つ要素でも、StyleAnimator が扱わないフィールドは即時に
    /// 効く。ここを飛ばすと `.spring_transition()` を足した瞬間に `.active()` の
    /// scale が黙って死ぬ — 一番たちの悪い形になる。
    #[test]
    fn animated_elements_still_get_the_fields_the_animator_cannot_reach() {
        let el = div()
            .id("b")
            .bg(Color::BLACK)
            .spring_transition(300.0, 25.0)
            .active(|s| s.scale(0.95).bg(Color::WHITE));
        let out = folded(el, None, Some("b"));

        assert_eq!(out.style.scale, 0.95, "scale は animator が扱わない → 即時");
        assert_eq!(
            out.style.background, Color::BLACK,
            "bg は animator の担当 → ここでは触らない (補間を潰さない)"
        );
    }

    /// レイアウトを変えるフィールドも畳める。畳みは build の前に走るので、
    /// taffy は畳んだ後の値をそのまま測る。
    #[test]
    fn state_styles_can_change_layout() {
        let el = div().id("b").w(Px(100.0)).h(Px(40.0)).active(|s| s.w(Px(120.0)));
        let out = folded(el, None, Some("b"));
        let result = build_tree(&out, 800.0, 600.0);
        let region = result.hit_regions.iter().find(|r| r.id.as_deref() == Some("b")).unwrap();

        assert_eq!(region.rect.size.width, 120.0);
    }

    /// `button()` は既定で押し込みの手応えを持つ — consumer が毎回組み立てないで済む。
    #[test]
    fn button_has_a_default_press_affordance() {
        let b = button("OK").id("ok");
        assert!(b.active_style.is_some(), "button に既定の active_style が無い");

        let pressed = folded(button("OK").id("ok"), None, Some("ok"));
        assert!(pressed.style.scale < 1.0, "押下で縮むこと");
        let hovered = folded(button("OK").id("ok"), Some("ok"), None);
        assert!(hovered.style.scale > 1.0, "hover で少し持ち上がること");
    }

    // -----------------------------------------------------------------
    // scale — レイアウトを動かさない視覚 transform (#3)
    // -----------------------------------------------------------------

    /// scale は要素の**中心**を軸に効く。左上を軸にすると、hover で 1.1 に
    /// なった瞬間にウィジェットが右下へずれて見える。
    #[test]
    fn scale_pivots_on_the_center() {
        let root = div().w(Px(200.0)).h(Px(100.0)).children([
            div().w(Px(100.0)).h(Px(100.0)).bg(Color::WHITE).scaled(0.5),
        ]);
        let result = build_tree(&root, 800.0, 600.0);
        let r = result.render_list.rects().next().unwrap().rect;

        assert_eq!(r.size.width, 50.0);
        assert_eq!(r.size.height, 50.0);
        // 中心 (50, 50) は動かない → 原点は (25, 25)。
        assert_eq!(r.origin.x, 25.0);
        assert_eq!(r.origin.y, 25.0);
    }

    /// レイアウトはやり直さない。押されたボタンが縮んでも隣の行は動かない、が
    /// 押下フィードバックの前提。
    #[test]
    fn scale_does_not_move_siblings() {
        let scaled = div().w(Px(200.0)).flex_row().children([
            div().w(Px(100.0)).h(Px(40.0)).bg(Color::WHITE).scaled(0.5),
            div().w(Px(100.0)).h(Px(40.0)).bg(Color::BLACK),
        ]);
        let plain = div().w(Px(200.0)).flex_row().children([
            div().w(Px(100.0)).h(Px(40.0)).bg(Color::WHITE),
            div().w(Px(100.0)).h(Px(40.0)).bg(Color::BLACK),
        ]);
        let a = build_tree(&scaled, 800.0, 600.0);
        let b = build_tree(&plain, 800.0, 600.0);
        let sib_a = a.render_list.rects().nth(1).unwrap().rect;
        let sib_b = b.render_list.rects().nth(1).unwrap().rect;

        assert_eq!(sib_a.origin.x, sib_b.origin.x, "隣は動かない");
        assert_eq!(sib_a.size.width, sib_b.size.width, "隣は縮まない");
    }

    /// subtree 全部に乗る — 子の位置・寸法も、文字の大きさも。箱だけ縮んで
    /// 中身が元寸のままだと、押し込みではなく「枠が欠けた」ように見える。
    #[test]
    fn scale_cascades_to_children_and_text() {
        let root = div().w(Px(200.0)).h(Px(200.0)).scaled(0.5).children([
            div().w(Px(100.0)).h(Px(100.0)).bg(Color::WHITE).children([
                text("x").font_size(20.0),
            ]),
        ]);
        let result = build_tree(&root, 800.0, 600.0);

        let child = result.render_list.rects().next().unwrap().rect;
        assert_eq!(child.size.width, 50.0, "子も半分になる");
        let t = result.render_list.texts().next().unwrap();
        assert_eq!(t.font_size, 10.0, "文字も半分になる");
    }

    /// hit region も一緒に変換されること。見えている場所と押せる場所がずれると、
    /// 縮んだボタンの縁が「押せるのに反応しない」帯になる。
    #[test]
    fn scale_transforms_the_hit_region() {
        let root = div().w(Px(200.0)).h(Px(100.0)).children([
            div().id("btn").w(Px(100.0)).h(Px(100.0)).bg(Color::WHITE).scaled(0.5),
        ]);
        let result = build_tree(&root, 800.0, 600.0);
        let region = result
            .hit_regions
            .iter()
            .find(|r| r.id.as_deref() == Some("btn"))
            .expect("hit region for btn");

        assert_eq!(region.rect.origin.x, 25.0);
        assert_eq!(region.rect.size.width, 50.0);
    }

    /// scale 下でも、スクロールの採寸は**レイアウト空間**のまま報告される。
    ///
    /// `content_*` は taffy の値（素の px）で、`scroll_y` も素の px。viewport だけを
    /// 画面 px にすると、縮んだパネルの中のスクロールが「まだ余地があるのに止まる」
    /// / 「無いのに動く」形でクランプを踏み外す。
    #[test]
    fn scroll_measures_stay_in_layout_space_under_scale() {
        let rows = |scale: f32| {
            div().w(Px(200.0)).h(Px(200.0)).scaled(scale).children([
                div()
                    .scroll("pane")
                    .w(Px(100.0))
                    .h(Px(100.0))
                    .flex_col()
                    .children(
                        (0..10)
                            .map(|_| div().w(Px(100.0)).h(Px(40.0)).bg(ROW_COLOR))
                            .collect::<Vec<_>>(),
                    ),
            ])
        };
        let plain = build_tree(&rows(1.0), 800.0, 600.0);
        let scaled = build_tree(&rows(0.5), 800.0, 600.0);
        let a = &plain.scroll_measures["pane"];
        let b = &scaled.scroll_measures["pane"];

        assert_eq!(b.viewport_height, a.viewport_height, "viewport は scale で変わらない");
        assert_eq!(b.content_height, a.content_height, "content も変わらない");
        assert!(b.content_height > b.viewport_height, "採寸そのものが成立していること");
    }

    /// クリップ枠の padding も一緒に scale される。素の px を引くと、縮んだ
    /// コンテナのクリップだけが内側に食い込んで中身が余計に欠ける。
    #[test]
    fn clip_inset_scales_with_the_container() {
        let tree = |scale: f32| {
            div().w(Px(200.0)).h(Px(200.0)).scaled(scale).children([
                div()
                    .w(Px(100.0))
                    .h(Px(100.0))
                    .p_px(10.0)
                    .overflow_hidden()
                    .children([div().w(Px(200.0)).h(Px(200.0)).bg(ROW_COLOR)]),
            ])
        };
        let clip_of = |r: &BuildResult| {
            r.render_list
                .commands
                .iter()
                .find_map(|c| match c {
                    RenderCommand::PushClip(rect) => Some(*rect),
                    _ => None,
                })
                .expect("PushClip")
        };
        let plain = clip_of(&build_tree(&tree(1.0), 800.0, 600.0));
        let scaled = clip_of(&build_tree(&tree(0.5), 800.0, 600.0));

        // 素: 100 - 10*2 = 80。半分なら 50 - 5*2 = 40 でなければならない
        // (padding を scale し忘れると 50 - 10*2 = 30 になる)。
        assert_eq!(plain.size.width, 80.0);
        assert_eq!(scaled.size.width, 40.0);
    }

    /// 既定は 1.0 = 素通し。既存アプリの見た目が 1px も動かないこと。
    #[test]
    fn unscaled_geometry_is_untouched() {
        let root = div().w(Px(120.0)).h(Px(60.0)).bg(Color::WHITE).rounded_px(8.0);
        let result = build_tree(&root, 800.0, 600.0);
        let d = result.render_list.rects().next().unwrap();

        assert_eq!(d.rect.origin.x, 0.0);
        assert_eq!(d.rect.size.width, 120.0);
        assert_eq!(d.corner_radii.top_left, 8.0);
    }

    /// **割合で渡した点が、箱の大きさに合わせて解決されること (#75 の 11)。**
    ///
    /// `view()` の中では要素の幅が分からない (レイアウトはあとに走る) ので、
    /// アプリは「窓の幅からサイドバーを引く」といった計算を自分で書いていた。
    /// 箱が決まってから掛けるほうが、リサイズにもそのまま追随する。
    #[test]
    fn normalized_polyline_points_resolve_against_the_box() {
        use crate::element::*;
        let chart = |w: f32| {
            div().w(Px(w)).h(Px(100.0)).flex_col().child(
                polyline()
                    .points_normalized([(0.0, 1.0), (0.5, 0.0), (1.0, 0.5)])
                    .stroke_width(2.0)
                    .stroke_color(crate::Color::WHITE)
                    .w_full()
                    .h_full(),
            )
        };

        for width in [200.0, 640.0] {
            let r = build_tree(&chart(width), 800.0, 600.0);
            let drawn = r
                .render_list
                .commands
                .iter()
                .find_map(|c| match c {
                    RenderCommand::Polyline(p) => Some(p),
                    _ => None,
                })
                .expect("線が無い");
            assert_eq!(drawn.points[0], Point::new(0.0, 100.0), "左下");
            assert_eq!(drawn.points[1], Point::new(width / 2.0, 0.0), "真ん中の上");
            assert_eq!(drawn.points[2], Point::new(width, 50.0), "右の中ほど");
        }
    }

    /// **`goo()` は箱が 0×0 でも描かれ、形は箱の原点からの相対で置かれること。**
    /// 加えて、描画命令は木の順 — 前の兄弟の矩形と後ろの兄弟の矩形の**間**に入る
    /// (背景として使うので、後ろの中身に被ってはいけない)。
    #[test]
    fn goo_draws_from_a_zero_box_in_tree_order() {
        use crate::element::*;
        let tree = div()
            .w(Px(400.0))
            .h(Px(300.0))
            .child(div().pos(0.0, 0.0).w(Px(400.0)).h(Px(40.0)).bg(crate::Color::BLACK))
            .child(
                goo(Rect::new(10.0, 5.0, 60.0, 20.0), Rect::new(0.0, 40.0, 120.0, 80.0))
                    .pos(100.0, 50.0)
                    .goo_radii(10.0, 12.0)
                    .goo_smooth(24.0)
                    .goo_color(crate::Color::WHITE),
            )
            .child(div().pos(110.0, 100.0).w(Px(80.0)).h(Px(20.0)).bg(crate::Color::WHITE));

        let r = build_tree(&tree, 400.0, 300.0);
        let kinds: Vec<&str> = r
            .render_list
            .commands
            .iter()
            .filter_map(|c| match c {
                RenderCommand::Rect(_) => Some("rect"),
                RenderCommand::Goo(_) => Some("goo"),
                _ => None,
            })
            .collect();
        assert_eq!(kinds, ["rect", "goo", "rect"]);

        let g = r
            .render_list
            .commands
            .iter()
            .find_map(|c| match c {
                RenderCommand::Goo(g) => Some(*g),
                _ => None,
            })
            .expect("goo was not drawn");
        assert_eq!(g.a, Rect::new(110.0, 55.0, 60.0, 20.0));
        assert_eq!(g.b, Rect::new(100.0, 90.0, 120.0, 80.0));
        assert_eq!((g.radius_a, g.radius_b, g.smooth), (10.0, 12.0, 24.0));
        // The neck can bulge `smooth` past either shape.
        assert_eq!(g.bounds(), Rect::new(76.0, 31.0, 168.0, 163.0));
        // Flat by default: no gradient, rim or shadow.
        assert_eq!(g.color_end, g.color);
        assert_eq!((g.border_width, g.shadow_color.a), (0.0, 0.0));
    }

    /// The surface options (gradient, rim, shadow) reach the draw with the
    /// element's opacity folded in, and the shadow widens the bounds.
    #[test]
    fn goo_carries_its_surface_into_the_draw() {
        use crate::element::*;
        let shadow = BoxShadow {
            color: crate::Color::BLACK.with_alpha(0.4),
            offset: crate::Point::new(0.0, 10.0),
            blur: 20.0,
            spread: 0.0,
        };
        let tree = div().w(Px(400.0)).h(Px(300.0)).child(
            goo(Rect::new(10.0, 0.0, 20.0, 4.0), Rect::new(0.0, 10.0, 100.0, 80.0))
                .pos(0.0, 0.0)
                .goo_smooth(10.0)
                .goo_gradient(crate::Color::WHITE, crate::Color::BLACK)
                .goo_border(1.0, crate::Color::WHITE)
                .goo_shadow(shadow)
                .opacity(0.5),
        );
        let r = build_tree(&tree, 400.0, 300.0);
        let g = r
            .render_list
            .commands
            .iter()
            .find_map(|c| match c {
                RenderCommand::Goo(g) => Some(*g),
                _ => None,
            })
            .expect("goo was not drawn");
        assert_eq!((g.color.a, g.color_end.a), (0.5, 0.5));
        assert_eq!(g.color_end.r, 0.0);
        assert_eq!(g.border_width, 1.0);
        assert!((g.shadow_color.a - 0.2).abs() < 1e-6);
        assert_eq!((g.shadow_blur, g.shadow_offset.y), (20.0, 10.0));
        // Shadow reach: smooth 10 + blur 60, shifted 10 down.
        assert_eq!(g.bounds(), Rect::new(-70.0, -60.0, 240.0, 230.0));
    }

    /// **`polyline()` が、大きさを書かなくても描かれること。**
    ///
    /// 形を決めているのは点であって箱ではないのに、箱が 0 の要素は描画ごと
    /// 飛ばされていた。`flex_col` の中に置けば高さは中身なり = 0 になるので、
    /// 「明示的に w/h を書いた人だけ線が出る」状態で、panic もログも無い。
    #[test]
    fn a_polyline_draws_without_an_explicit_box() {
        use crate::element::*;
        let chart = |line: Element| {
            div()
                .w(Px(400.0))
                .h(Px(300.0))
                .flex_col()
                .child(div().id("chart").w(Px(300.0)).h(Px(120.0)).child(line))
        };
        let line = || {
            polyline()
                .points(vec![(0.0, 100.0), (80.0, 20.0), (160.0, 90.0)])
                .stroke_width(3.0)
                .stroke_color(crate::Color::WHITE)
        };

        for (label, tree) in [
            ("大きさ無し", chart(line())),
            ("大きさあり", chart(line().w_full().h_full())),
        ] {
            let r = build_tree(&tree, 400.0, 300.0);
            let drawn: Vec<&PolylineDraw> = r
                .render_list
                .commands
                .iter()
                .filter_map(|c| match c {
                    RenderCommand::Polyline(p) => Some(p),
                    _ => None,
                })
                .collect();
            assert_eq!(drawn.len(), 1, "{label}: 線が描かれていない");
            // 点は要素の箱が原点。chart は (0, 0) 始まり。
            assert_eq!(drawn[0].points[0], Point::new(0.0, 100.0), "{label}");
        }
    }

    /// CSS のピル (`rounded_px(999.0)`) は、半径が箱の半分に丸められて描かれる。
    /// 丸めないと SDF が全画素を「外」と判定し、背景が 1px も出ない (#71)。
    #[test]
    fn pill_radius_is_clamped_to_the_box() {
        let root = div()
            .w(Px(80.0))
            .h(Px(22.0))
            .bg(Color::WHITE)
            .rounded_px(999.0);
        let d = *build_tree(&root, 800.0, 600.0)
            .render_list
            .rects()
            .next()
            .unwrap();

        assert_eq!(d.corner_radii.to_array(), [11.0; 4]);
    }

    /// 丸めは scale 済みの箱に対して行う (半径も箱も同じ倍率で縮む)。
    #[test]
    fn pill_radius_is_clamped_after_scaling() {
        let root = div()
            .w(Px(80.0))
            .h(Px(22.0))
            .bg(Color::WHITE)
            .rounded_px(999.0)
            .scaled(0.5);
        let d = *build_tree(&root, 800.0, 600.0)
            .render_list
            .rects()
            .next()
            .unwrap();

        assert_eq!(d.rect.size.height, 11.0);
        assert_eq!(d.corner_radii.to_array(), [5.5; 4]);
    }

    /// button の label はコントロールのキャプションであって本文ではないので、
    /// フラグに関係なく常に非選択。
    #[test]
    fn button_labels_are_never_selectable() {
        let result = build_tree(&button("OK"), 800.0, 600.0);
        let label = result.render_list.texts().next().unwrap();
        assert_eq!(&*label.content, "OK");
        assert!(label.no_select);
    }

    #[test]
    fn nested_layout() {
        let root = div()
            .w(Px(400.0))
            .h(Px(300.0))
            .bg(Color::BLACK)
            .flex_col()
            .p(Px(10.0))
            .gap(5.0)
            .children([
                div().w(Px(100.0)).h(Px(50.0)).bg(Color::WHITE),
                div().w(Px(100.0)).h(Px(50.0)).bg(Color::WHITE),
            ]);

        let result = build_tree(&root, 800.0, 600.0);
        // Parent + 2 children = 3 rects
        assert_eq!(result.render_list.rect_count(), 3);

        let rects: Vec<_> = result.render_list.rects().collect();
        // First rect is the parent
        assert!((rects[0].rect.size.width - 400.0).abs() < 0.1);
        // Children should be inside the parent with padding offset
        // Their x should be >= parent_x + padding
        let child1_x = rects[1].rect.origin.x;
        let child1_y = rects[1].rect.origin.y;
        assert!(child1_x >= 10.0 - 0.1, "child1 x={child1_x} should be >= ~10");
        assert!(child1_y >= 10.0 - 0.1, "child1 y={child1_y} should be >= ~10");
        // Second child is below first + gap
        let child2_y = rects[2].rect.origin.y;
        assert!(child2_y > child1_y + 49.0, "child2 y={child2_y} should be > child1_y + 50");
    }

    #[test]
    fn button_produces_rect_and_text() {
        let root = button("Click me")
            .accent(Color::new(0.4, 0.3, 1.0, 1.0));

        let result = build_tree(&root, 800.0, 600.0);
        assert_eq!(result.render_list.rect_count(), 1);
        assert_eq!(result.render_list.text_count(), 1);

        let text_cmd = result.render_list.texts().next().unwrap();
        assert_eq!(&*text_cmd.content, "Click me");
    }

    #[test]
    fn clickable_element_creates_hit_region() {
        let root = div()
            .w(Px(100.0))
            .h(Px(100.0))
            .bg(Color::WHITE)
            .id("box");

        let result = build_tree(&root, 800.0, 600.0);
        assert_eq!(result.hit_regions.len(), 1);
        assert!(result.hit_regions[0].clickable);
    }

    // G6: wants_pointer — id 付き要素の上では true、 装飾だけの背景 div や
    // 何も無い領域では false。 3D ホストアプリのカメラ操作排他の判定面。
    #[test]
    fn wants_pointer_only_over_interactive_regions() {
        let root = div()
            .w(Px(800.0))
            .h(Px(600.0))
            .bg(Color::BLACK) // decorative background — must NOT capture
            .flex_col()
            .children([
                div().id("panel").w(Px(200.0)).h(Px(100.0)).bg(Color::WHITE),
                div().w(Px(200.0)).h(Px(100.0)).bg(Color::WHITE), // no id
            ]);
        let result = build_tree(&root, 800.0, 600.0);
        assert!(result.wants_pointer(50.0, 50.0), "over id-bearing panel");
        assert!(
            !result.wants_pointer(50.0, 150.0),
            "plain div without id must not capture"
        );
        assert!(!result.wants_pointer(700.0, 500.0), "empty background");
        assert_eq!(
            result.hit_region_at(50.0, 50.0).and_then(|r| r.id.as_deref()),
            Some("panel")
        );
    }

    // G4: collapsing_section — open なら children が描画され、 closed なら
    // header だけになる。
    #[test]
    fn collapsing_section_renders_children_only_when_open() {
        let body = || vec![text("body-row").font_size(12.0).color(Color::WHITE)];
        let closed = div().w(Px(300.0)).h(Px(300.0)).child(
            crate::forms::collapsing_section(
                "sec", "Section", false, Color::WHITE, Color::BLACK, body(),
            ),
        );
        let opened = div().w(Px(300.0)).h(Px(300.0)).child(
            crate::forms::collapsing_section(
                "sec", "Section", true, Color::WHITE, Color::BLACK, body(),
            ),
        );
        let closed_texts: Vec<String> = build_tree(&closed, 800.0, 600.0)
            .render_list.texts().map(|t| t.content.to_string()).collect();
        let opened_texts: Vec<String> = build_tree(&opened, 800.0, 600.0)
            .render_list.texts().map(|t| t.content.to_string()).collect();
        assert!(!closed_texts.iter().any(|t| t == "body-row"));
        assert!(opened_texts.iter().any(|t| t == "body-row"));
        // Disclosure arrow flips.
        assert!(closed_texts.iter().any(|t| t == "\u{25B6}"));
        assert!(opened_texts.iter().any(|t| t == "\u{25BC}"));
    }

    #[test]
    fn percentage_sizing() {
        let root = div()
            .w_full()
            .h_full()
            .bg(Color::BLACK);

        let result = build_tree(&root, 800.0, 600.0);
        assert_eq!(result.render_list.rect_count(), 1);

        let rect_cmd = result.render_list.rects().next().unwrap();
        assert!((rect_cmd.rect.size.width - 800.0).abs() < 0.1);
        assert!((rect_cmd.rect.size.height - 600.0).abs() < 0.1);
    }
}

#[cfg(test)]
mod layout_debug {
    use super::*;
    use crate::element::*;
    use crate::Color;

    #[test]
    fn taffy_stretch_directly() {
        // Test Taffy directly to see if align_items: Stretch works
        let mut taffy: TaffyTree<()> = TaffyTree::new();

        let child = taffy.new_leaf(TaffyStyle {
            size: TaffySize {
                width: taffy::Dimension::AUTO,
                height: taffy::Dimension::length(45.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        }).unwrap();

        let root = taffy.new_with_children(TaffyStyle {
            display: taffy::Display::Flex,
            flex_direction: taffy::FlexDirection::Column,
            align_items: Some(taffy::AlignItems::STRETCH),
            size: TaffySize {
                width: taffy::Dimension::length(1100.0),
                height: taffy::Dimension::length(700.0),
            },
            ..Default::default()
        }, &[child]).unwrap();

        taffy.compute_layout(root, TaffySize {
            width: AvailableSpace::Definite(1100.0),
            height: AvailableSpace::Definite(700.0),
        }).unwrap();

        let root_layout = taffy.layout(root).unwrap();
        let child_layout = taffy.layout(child).unwrap();

        println!("ROOT:  size=({}, {})", root_layout.size.width, root_layout.size.height);
        println!("CHILD: pos=({}, {}) size=({}, {})",
            child_layout.location.x, child_layout.location.y,
            child_layout.size.width, child_layout.size.height);

        assert!((child_layout.size.width - 1100.0).abs() < 1.0,
            "Expected child width ~1100, got {}", child_layout.size.width);
        assert!((child_layout.size.height - 45.0).abs() < 1.0,
            "Expected child height ~45, got {}", child_layout.size.height);
    }

    #[test]
    fn build_tree_stretch() {
        // Test via build_tree: does a child without explicit width get stretched?
        let root = div()
            .w(Px(1100.0)).h(Px(700.0))
            .bg(Color::BLACK)
            .flex_col()
            .children([
                div().h(Px(45.0)).bg(Color::WHITE),
            ]);
        let result = build_tree(&root, 1100.0, 700.0);
        let rects: Vec<_> = result.render_list.rects().collect();

        println!("rect count: {}", rects.len());
        for (i, r) in rects.iter().enumerate() {
            println!("  [{}] pos=({:.1}, {:.1}) size=({:.1}x{:.1})",
                i, r.rect.origin.x, r.rect.origin.y,
                r.rect.size.width, r.rect.size.height);
        }

        assert!(rects.len() >= 2, "Expected at least 2 rects, got {}", rects.len());
        assert!((rects[1].rect.size.width - 1100.0).abs() < 1.0,
            "Child should stretch to 1100, got {}", rects[1].rect.size.width);
    }
}

#[cfg(test)]
mod font_family_threading_tests {
    use super::*;
    use crate::element::Px;
    use crate::render_list::RenderCommand;
    use std::cell::RefCell;

    /// TextMeasure mock that records the font_family of every measure call.
    struct CapturingMeasure(RefCell<Vec<Option<String>>>);
    impl TextMeasure for CapturingMeasure {
        fn measure(
            &self,
            content: &str,
            font_size: f32,
            _bold: bool,
            _monospace: bool,
            font_family: Option<&str>,
            _max_width: Option<f32>,
            _max_lines: Option<u32>,
            _typo: Typography,
        ) -> crate::TextMetrics {
            self.0.borrow_mut().push(font_family.map(str::to_string));
            crate::TextMetrics::new(
                content.len() as f32 * font_size * 0.6,
                font_size * 1.4,
                font_size * 1.08,
            )
        }

        fn caret_pos(&self, content: &str, byte_offset: usize, shape: TextShape<'_>) -> CaretPos {
            crate::build::approx_caret::caret_pos(content, byte_offset, shape.font_size * 0.6, shape.font_size * 1.4)
        }

        fn offset_at(&self, content: &str, point: (f32, f32), shape: TextShape<'_>) -> usize {
            crate::build::approx_caret::offset_at(content, point, shape.font_size * 0.6, shape.font_size * 1.4)
        }

        fn range_rects(
            &self,
            content: &str,
            range: (usize, usize),
            shape: TextShape<'_>,
        ) -> Vec<Rect> {
            crate::build::approx_caret::range_rects(content, range, shape.font_size * 0.6, shape.font_size * 1.4)
        }
    }

    /// `.font_family()` must survive the trip: Element → measure callback →
    /// TextDraw render command.
    #[test]
    fn font_family_reaches_measure_and_text_draw() {
        let root = crate::element::div().w(Px(200.0)).h(Px(50.0)).children([
            crate::element::text("preview").mono().font_family("HackGen"),
            crate::element::text("plain").mono(),
        ]);
        let m = CapturingMeasure(RefCell::new(Vec::new()));
        let result = build_tree_measured(&root, 200.0, 50.0, &m);

        let seen = m.0.borrow();
        assert!(
            seen.contains(&Some("HackGen".to_string())),
            "measure never saw the override: {seen:?}"
        );

        let texts: Vec<(&str, Option<&str>)> = result
            .render_list
            .commands
            .iter()
            .filter_map(|c| match c {
                RenderCommand::Text(d) => Some((&*d.content, d.font_family.as_deref())),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            vec![("preview", Some("HackGen")), ("plain", None)],
            "TextDraw font_family wrong"
        );
    }

    /// `.rotation()` は長らく RectDraw にしか渡っていなかった（= text に付けても
    /// 効かない）。text / button の両方で TextDraw まで届くこと、付けていない
    /// 要素は 0.0 のままであることを固定する。
    #[test]
    fn rotation_reaches_text_and_button_draws() {
        let angle = std::f32::consts::FRAC_PI_2;
        let root = crate::element::div().w(Px(400.0)).h(Px(200.0)).children([
            crate::element::text("回転注記").rotation(angle),
            crate::element::text("水平注記"),
            crate::element::button("回転ラベル").rotation(angle),
        ]);
        let result = build_tree(&root, 400.0, 200.0);

        let texts: Vec<(&str, f32)> = result
            .render_list
            .commands
            .iter()
            .filter_map(|c| match c {
                RenderCommand::Text(d) => Some((&*d.content, d.rotation)),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            vec![("回転注記", angle), ("水平注記", 0.0), ("回転ラベル", angle)],
            "TextDraw rotation wrong"
        );
    }
}

/// Container min-size is 0, not CSS `min-*: auto`.
///
/// See the comment at the `Div` arm of `convert_to_taffy_style`. These lock in
/// the two symptoms that `min-*: auto` produced — a scroll pane whose viewport
/// swallowed its own content, and text that refused to wrap in a flex row —
/// both of which previously needed a `min_h(0)` / `min_w(0)` on an *ancestor*
/// the author had to go find.
#[cfg(test)]
mod container_min_size_tests {
    use super::*;
    use crate::element::*;

    /// The tree from issue #60: a header plus a `grow(1.0)` row wrapping an
    /// `overflow_scroll` pane. Under `min-*: auto` the row inflated to the
    /// content height and the pane's viewport came out equal to its content,
    /// so there was nothing to scroll.
    fn scroll_tree(pane: fn(Element) -> Element, row: fn(Element) -> Element) -> Element {
        let content: Vec<Element> = (0..200)
            .map(|i| text(format!("row {i}")).font_size(13.0))
            .collect();
        div().flex_col().w_full().h_full().children(vec![
            div().h(Px(56.0)).shrink(0.0).child(text("header")),
            row(div().flex_row().w_full().grow(1.0)).children(vec![
                pane(div().flex_col().grow(1.0).scroll("body")).children(content),
            ]),
        ])
    }

    /// 900px window minus a 56px header — the pane should see 844, whatever
    /// combination of hints the author did or didn't write.
    #[test]
    fn scroll_pane_gets_the_leftover_height_without_any_min_hint() {
        let cases: Vec<(&str, Element)> = vec![
            ("h_full only", scroll_tree(|p| p.h_full(), |r| r)),
            ("no hints at all", scroll_tree(|p| p, |r| r)),
            ("min_h(0) on the pane", scroll_tree(|p| p.h_full().min_h(Px(0.0)), |r| r)),
            ("min_h(0) on the row", scroll_tree(|p| p.h_full(), |r| r.min_h(Px(0.0)))),
            ("fixed height row", scroll_tree(|p| p.h_full(), |r| r.h(Px(844.0)))),
        ];
        for (label, tree) in cases {
            let m = build_tree(&tree, 1200.0, 900.0).scroll_measures["body"].clone();
            assert_eq!(m.viewport_height, 844.0, "{label}: viewport should be the leftover height");
            assert!(
                m.content_height > m.viewport_height,
                "{label}: content {} must exceed viewport {} or there is nothing to scroll",
                m.content_height,
                m.viewport_height,
            );
        }
    }

    /// **素の `div()` を 1 枚挟んでも、スクロール枠が余りの高さに収まること。**
    ///
    /// v0.14.2 まで、入れ物の縦の `min_height: 0` は「中身より小さくなれないと
    /// 困る」文脈 (`grow` / `overflow` / `max_height`) だけに絞っていた。taffy 0.9
    /// までの膨らみ ([#60]) を踏まないためだが、**絞りの外に居る素の `div()` が
    /// 間に 1 枚あるだけ**で、そこが中身の高さまで伸び、中のスクロール枠も一緒に
    /// 伸びて**スクロールが黙って効かなくなる**。見た目は正しいので気づけない。
    ///
    /// taffy 0.14 で上流が直ったので絞りを外した。ここはその穴が塞がったままで
    /// あることの見張り。
    ///
    /// [#60]: https://github.com/Mutafika/sabitori/issues/60
    #[test]
    fn a_plain_wrapper_does_not_inflate_the_scroll_pane() {
        let content: Vec<Element> = (0..200)
            .map(|i| text(format!("row {i}")).font_size(13.0))
            .collect();
        let tree = div().flex_col().w_full().h_full().children(vec![
            div().h(Px(56.0)).shrink(0.0).child(text("header")),
            // ★ 素の div — grow も overflow も max_height も書いていない。
            div()
                .flex_col()
                .children(vec![div().flex_col().h_full().scroll("body").children(content)]),
        ]);

        let m = build_tree(&tree, 1200.0, 900.0).scroll_measures["body"].clone();

        assert_eq!(
            m.viewport_height, 844.0,
            "素の div が中身の高さまで膨らんでいる (900 - ヘッダ 56 に収まっていない)"
        );
        assert!(
            m.content_height > m.viewport_height,
            "中身 {} が枠 {} を超えていない = スクロールするものが無い",
            m.content_height,
            m.viewport_height,
        );
    }

    /// **padding のあるカードが、中身の合計どおりの高さになること (#60)。**
    ///
    /// 子がコンテナ (`div`) だと、親の箱だけが縦に伸びて下に空白が余っていた。
    /// 子の位置も大きさも正しいので、余った空白の理由がどこにも見えない。
    /// 余分は子 1 個あたり `max(0, padding*2 - 子の高さ)` — padding 32 の
    /// ログインカードで 49px、エラー表示が 1 個増えるたびに 31px 増えた。
    #[test]
    fn a_padded_card_is_exactly_its_padding_plus_its_children() {
        let card = |p: f32, inner_pad: f32| {
            let child = div()
                .id("a")
                .p(Px(inner_pad))
                .child(div().h(Px(15.0)));
            div()
                .id("card")
                .w(Px(380.0))
                .p(Px(p))
                .flex_col()
                .children([child, div().id("last").h(Px(10.0))])
        };

        for (p, inner_pad) in [(10.0, 0.0), (32.0, 0.0), (32.0, 11.0), (10.0, 5.0)] {
            let tree = div()
                .w(Px(1280.0))
                .h(Px(820.0))
                .flex_col()
                .items_center()
                .child(card(p, inner_pad));
            let built = build_tree(&tree, 1280.0, 820.0);
            let h = built
                .hit_regions
                .iter()
                .find(|r| r.id.as_deref() == Some("card"))
                .expect("card")
                .rect
                .size
                .height;
            let expected = p * 2.0 + (15.0 + inner_pad * 2.0) + 10.0;
            assert_eq!(
                h, expected,
                "padding {p} / 子の padding {inner_pad}: カードが {h}px (期待 {expected}px)"
            );
        }
    }

    /// **grid の 2 段目の子が、1 段目の行の高さに引き伸ばされないこと (#60)。**
    ///
    /// トラック (グリッド全体) は正しいのに子だけがはみ出すので、下の段と
    /// 重なる。2 列のフォームで 1 段目のドロップダウンを開くと、下の段の欄が
    /// 全部伸びる、という形で表に出た。
    #[test]
    fn grid_items_in_later_rows_keep_their_own_height() {
        let item = |id: &str, h: f32| {
            div()
                .id(id)
                .flex_col()
                .children([div().h(Px(40.0)), div().h(Px(h))])
        };
        let tree = div().w(Px(600.0)).h(Px(600.0)).flex_col().child(
            grid()
                .id("grid")
                .w_full()
                .grid_cols(vec![Track::fr(1.0), Track::fr(1.0)])
                .gap(10.0)
                .children([
                    item("a", 200.0),
                    item("b", 175.0),
                    item("c", 150.0),
                    item("d", 75.0),
                ]),
        );

        let built = build_tree(&tree, 600.0, 600.0);
        let height = |id: &str| {
            built
                .hit_regions
                .iter()
                .find(|r| r.id.as_deref() == Some(id))
                .unwrap_or_else(|| panic!("{id} が居ない"))
                .rect
                .size
                .height
        };

        // 同じ段の中で低い方が段の高さまで伸びるのは CSS どおり (align: stretch)。
        // 壊れていたのは、2 段目が**1 段目の**高さまで伸びていたこと。
        assert_eq!(height("a"), 240.0, "1 段目 = 40 + 200");
        assert_eq!(height("b"), 240.0, "1 段目のもう 1 枚も段の高さ");
        assert_eq!(height("c"), 190.0, "2 段目 = 40 + 150 (1 段目の 240 ではない)");
        assert_eq!(height("d"), 190.0, "2 段目のもう 1 枚も 2 段目の高さ");
        assert_eq!(height("grid"), 440.0, "全体は 240 + gap 10 + 190");
    }

    /// **上流 (Taffy) の挙動そのものを置いておく。**
    ///
    /// Taffy 0.7.7 / 0.8 / 0.9 には「子コンテナに定値の `min_height` があると、
    /// padding を持つ親の自動高さが `max(0, padding*2 - 子の高さ)` だけ膨らむ」
    /// という挙動があった ([#60])。`min_width` だけなら起きない = 縦だけの話。
    /// そのため v0.14.2 まで、入れ物の縦の `min_height: 0` は「中身より小さく
    /// なれないと困る」文脈 (`grow` / `overflow` / `max_height`) だけに絞って
    /// いた。
    ///
    /// **taffy 0.14 で上流が直った。** 絞り込みは外し、入れ物の縦も横と同じ
    /// 素の 0 に戻してある。ここは**上流が戻らないこと**の見張り — 落ちたら、
    /// taffy を下げたか、上流が再発させたかのどちらか。
    ///
    /// [#60]: https://github.com/Mutafika/sabitori/issues/60
    #[test]
    fn upstream_taffy_does_not_inflate_a_padded_parent() {
        use taffy::prelude::*;

        fn card_height(p: f32, child_min_zero: bool) -> f32 {
            let mut t: TaffyTree<()> = TaffyTree::new();
            let content = t
                .new_leaf(Style {
                    size: Size { width: auto(), height: length(15.0) },
                    ..Default::default()
                })
                .unwrap();
            let child = t
                .new_with_children(
                    Style {
                        min_size: if child_min_zero {
                            Size { width: length(0.0), height: length(0.0) }
                        } else {
                            Size { width: auto(), height: auto() }
                        },
                        ..Default::default()
                    },
                    &[content],
                )
                .unwrap();
            let last = t
                .new_leaf(Style {
                    size: Size { width: auto(), height: length(10.0) },
                    ..Default::default()
                })
                .unwrap();
            let card = t
                .new_with_children(
                    Style {
                        flex_direction: FlexDirection::Column,
                        size: Size { width: length(380.0), height: auto() },
                        padding: Rect {
                            left: length(p),
                            right: length(p),
                            top: length(p),
                            bottom: length(p),
                        },
                        ..Default::default()
                    },
                    &[child, last],
                )
                .unwrap();
            t.compute_layout(card, Size::MAX_CONTENT).unwrap();
            t.layout(card).unwrap().size.height
        }

        for p in [10.0, 32.0] {
            let expected = p * 2.0 + 15.0 + 10.0;
            assert_eq!(card_height(p, false), expected, "min auto (正しい)");
            assert_eq!(
                card_height(p, true),
                expected,
                "padding {p}: 子に min_size: 0 があると親が膨らむ"
            );
        }
    }

    /// Deterministic measurer that actually wraps: the width is capped at the
    /// offered `max_width` and the height grows with the line count. Real apps
    /// always run with a measurer, and the `Text` arm only falls back to a
    /// natural-width minimum when there isn't one.
    struct WrappingMeasure;

    impl TextMeasure for WrappingMeasure {
        fn measure(
            &self,
            content: &str,
            font_size: f32,
            _bold: bool,
            _monospace: bool,
            _font_family: Option<&str>,
            max_width: Option<f32>,
            _max_lines: Option<u32>,
            _typo: crate::Typography,
        ) -> crate::TextMetrics {
            let natural = content.chars().count() as f32 * font_size * 0.5;
            let width = match max_width {
                Some(w) if w > 0.0 && w < natural => w,
                _ => natural,
            };
            let lines = (natural / width.max(1.0)).ceil().max(1.0);
            crate::TextMetrics {
                size: crate::Size { width, height: lines * font_size },
                baseline: font_size * 0.8,
            }
        }

        fn caret_pos(&self, content: &str, byte_offset: usize, shape: TextShape<'_>) -> CaretPos {
            crate::build::approx_caret::caret_pos(content, byte_offset, shape.font_size * 0.5, shape.font_size * 1.0)
        }

        fn offset_at(&self, content: &str, point: (f32, f32), shape: TextShape<'_>) -> usize {
            crate::build::approx_caret::offset_at(content, point, shape.font_size * 0.5, shape.font_size * 1.0)
        }

        fn range_rects(
            &self,
            content: &str,
            range: (usize, usize),
            shape: TextShape<'_>,
        ) -> Vec<Rect> {
            crate::build::approx_caret::range_rects(content, range, shape.font_size * 0.5, shape.font_size * 1.0)
        }
    }

    /// The horizontal half of the same root: a flex row must be allowed to
    /// shrink below its text's natural width, or the text never wraps.
    #[test]
    fn text_wraps_in_a_flex_row_without_a_min_width_hint() {
        let long = "wrap ".repeat(60);
        let tree = div().flex_row().w(Px(200.0)).h(Px(400.0)).child(
            div().flex_col().grow(1.0).child(text(long).font_size(13.0)),
        );
        let build = build_tree_measured(&tree, 200.0, 400.0, &WrappingMeasure);
        let laid_out = build
            .render_list
            .texts()
            .find(|t| t.content.starts_with("wrap"))
            .expect("the text should be laid out");
        // `max_width` is the wrap constraint handed to the shaper. If the
        // column inflated to the text's natural width, this comes out far
        // wider than the row and the text renders as one long line.
        assert!(
            laid_out.max_width <= 200.0,
            "wrap width {} exceeds the 200px row, so the text never wraps",
            laid_out.max_width,
        );
    }

    /// An explicit minimum still wins — the change only reinterprets *unset*.
    #[test]
    fn an_explicit_min_is_still_honoured() {
        let tree = div()
            .flex_col()
            .w(Px(400.0))
            .h(Px(100.0))
            .child(div().id("floor").grow(1.0).min_h(Px(300.0)));
        let build = build_tree(&tree, 400.0, 400.0);
        let floor = build
            .hit_regions
            .iter()
            .find(|r| r.id.as_deref() == Some("floor"))
            .expect("the child should be laid out");
        assert_eq!(floor.rect.size.height, 300.0, "min_h(300) should beat the 100px parent");
    }
}

#[cfg(test)]
mod a11y_tests {
    use super::*;
    use crate::element::{div, button, text, Dimension::Px, Role};

    fn region<'a>(b: &'a BuildResult, id: &str) -> &'a HitRegion {
        b.hit_regions
            .iter()
            .find(|r| r.id.as_deref() == Some(id))
            .unwrap_or_else(|| panic!("{id} が hit_regions に居ない"))
    }

    /// 窓のつかみどころ (`.window_drag()`) は id が無くても押下を受ける領域になり、
    /// 中の押せる物 (タブ) はその手前に並ぶ。押下の解決は「点を含む最前面の
    /// 領域」なので、この順で「タブを押せば押せる・空いた所なら窓が動く」が決まる。
    #[test]
    fn window_drag_makes_a_region_behind_its_children() {
        let root = div().w(Px(400.0)).h(Px(300.0)).child(
            div().window_drag().w(Px(400.0)).h(Px(38.0)).child(
                div().id("tab").w(Px(100.0)).h(Px(38.0)),
            ),
        );
        let b = build_tree(&root, 400.0, 300.0);

        let bar = b
            .hit_regions
            .iter()
            .position(|r| r.window_drag)
            .expect("つかみどころが領域になっていない");
        assert!(b.hit_regions[bar].is_interactive(), "押下を受けない (下へ抜ける)");
        assert!(!b.hit_regions[bar].clickable, "つかみどころ自身はクリック先ではない");
        let tab = b.hit_regions.iter().position(|r| r.id.as_deref() == Some("tab")).unwrap();
        assert!(tab < bar, "タブがつかみどころより奥にいる");
        assert!(!region(&b, "tab").window_drag, "子へ印が移っている");
    }

    /// 窓の操作 (`.window_action(..)`) は付けた要素の領域にだけ載り、つかみどころの
    /// 帯の中でも手前に来る (押せば窓が動かずにボタンが押される)。無効なら載らない。
    #[test]
    fn window_action_rides_on_its_own_region() {
        use crate::element::WindowAction;
        let root = div().w(Px(400.0)).h(Px(300.0)).child(
            div().window_drag().w(Px(400.0)).h(Px(38.0)).flex_row().children([
                div().id("min").w(Px(40.0)).h(Px(38.0)).window_action(WindowAction::Minimize),
                div()
                    .id("close")
                    .w(Px(40.0))
                    .h(Px(38.0))
                    .window_action(WindowAction::Close)
                    .disabled(true),
                div().id("plain").w(Px(40.0)).h(Px(38.0)),
            ]),
        );
        let b = build_tree(&root, 400.0, 300.0);

        assert_eq!(region(&b, "min").window_action, Some(WindowAction::Minimize));
        assert!(region(&b, "min").clickable);
        assert_eq!(region(&b, "close").window_action, None, "無効なのに窓を閉じる");
        assert_eq!(region(&b, "plain").window_action, None);
        let bar = b.hit_regions.iter().position(|r| r.window_drag).unwrap();
        let min = b.hit_regions.iter().position(|r| r.id.as_deref() == Some("min")).unwrap();
        assert!(min < bar, "ボタンがつかみどころより奥にいる");
        assert_eq!(b.hit_regions[bar].window_action, None, "親の帯へ印が移っている");
    }

    /// 右クリックを下へ通す印 (`.right_click_through()`) は、付けた要素の領域にだけ載る。
    /// 子 (メニューの項目) に移ると、項目の上の右クリックまで下へ抜けてしまう。
    #[test]
    fn right_click_through_marks_only_its_own_region() {
        let root = div().w(Px(400.0)).h(Px(300.0)).child(
            div()
                .id("backdrop")
                .right_click_through()
                .w(Px(400.0))
                .h(Px(300.0))
                .child(div().id("item").w(Px(100.0)).h(Px(30.0))),
        );
        let b = build_tree(&root, 400.0, 300.0);

        assert!(region(&b, "backdrop").right_click_through);
        assert!(!region(&b, "item").right_click_through, "子へ印が移っている");
    }

    /// 役割とラベルがビルド結果まで運ばれること。 ここに載らないと、
    /// 支援技術に渡す層 (accesskit アダプタ) が何も組めない。
    #[test]
    fn role_and_label_reach_the_build() {
        let root = div().w(Px(200.0)).h(Px(100.0)).child(
            div()
                .id("close")
                .w(Px(40.0))
                .h(Px(40.0))
                .role(Role::Button)
                .label("閉じる"),
        );
        let b = build_tree(&root, 200.0, 100.0);
        let r = region(&b, "close");
        assert_eq!(r.role, Some(Role::Button));
        assert_eq!(r.label.as_deref(), Some("閉じる"));
    }

    /// **役割だけを持つ要素も領域として出ること。**
    ///
    /// 見出しや画像の alt はクリックもフォーカスもしない。 それらが落ちると、
    /// 支援技術から見える内容が「押せるものだけ」になってしまう。
    #[test]
    fn semantics_only_elements_are_not_dropped() {
        let root = div().w(Px(200.0)).h(Px(100.0)).children([
            // id も handler も focusable も無い。 役割だけ。
            div().w(Px(200.0)).h(Px(30.0)).heading(2).label("設定"),
            div().w(Px(200.0)).h(Px(30.0)).role(Role::Image).label("地図"),
        ]);
        let b = build_tree(&root, 200.0, 100.0);

        let heading = b
            .hit_regions
            .iter()
            .find(|r| r.role == Some(Role::Heading))
            .expect("見出しが落ちている");
        assert_eq!(heading.label.as_deref(), Some("設定"));
        assert_eq!(heading.heading_level, Some(2));

        assert!(
            b.hit_regions.iter().any(|r| r.role == Some(Role::Image)),
            "画像が落ちている"
        );
    }

    /// `button()` は既定で役割を名乗ること。 呼び出し側が毎回書かないで済む。
    #[test]
    fn button_declares_its_role_by_default() {
        let root = div()
            .w(Px(200.0))
            .h(Px(100.0))
            .child(button("保存").id("save"));
        let b = build_tree(&root, 200.0, 100.0);
        assert_eq!(region(&b, "save").role, Some(Role::Button));
    }

    /// 役割を書いていない普通の `div` は `None` のまま。 嘘の役割を作らない。
    #[test]
    fn plain_containers_claim_no_role() {
        let root = div()
            .w(Px(200.0))
            .h(Px(100.0))
            .child(div().id("wrap").w(Px(50.0)).h(Px(50.0)).child(text("x")));
        let b = build_tree(&root, 200.0, 100.0);
        assert_eq!(region(&b, "wrap").role, None);
    }

    /// **役割を足しただけで、 親のクリックが死んではいけない。**
    ///
    /// `.role()` / `.label()` だけを持つ子は hit region に出る (支援技術に
    /// 渡すため) が、 ポインタは透過しなければならない。 これを間違えると、
    /// 表のセルに `Role::Cell` を書いた瞬間に行が押せなくなる。
    #[test]
    fn semantic_only_regions_are_transparent_to_the_pointer() {
        let root = div().w(Px(200.0)).h(Px(100.0)).child(
            div()
                .id("row")
                .w(Px(200.0))
                .h(Px(40.0))
                // 意味だけの子。 id もハンドラも持たない。
                .child(div().role(Role::Cell).w(Px(200.0)).h(Px(40.0))),
        );
        let b = build_tree(&root, 200.0, 100.0);

        // セルは hit_regions には居る (支援技術のために必要)。
        assert!(
            b.hit_regions.iter().any(|r| r.role == Some(Role::Cell)),
            "意味の領域は出ていること"
        );
        // でもポインタ解決には出てこない。
        let hit = b.hit_region_at(100.0, 20.0).expect("何かに当たること");
        assert_eq!(
            hit.id.as_deref(),
            Some("row"),
            "セルを透過して行に当たること"
        );
    }

    /// 逆に、 役割を持っていても押せる要素 (`role` + `id`) は透過しない。
    #[test]
    fn a_region_that_is_both_semantic_and_clickable_still_takes_the_click() {
        let root = div().w(Px(200.0)).h(Px(100.0)).child(
            div()
                .id("outer")
                .w(Px(200.0))
                .h(Px(40.0))
                .child(div().id("inner").role(Role::Button).w(Px(200.0)).h(Px(40.0))),
        );
        let b = build_tree(&root, 200.0, 100.0);
        assert_eq!(
            b.hit_region_at(100.0, 20.0).and_then(|r| r.id.as_deref()),
            Some("inner"),
            "id を持つ手前の要素が勝つ"
        );
    }
}

#[cfg(test)]
mod grid_tests {
    use super::*;
    use crate::element::{div, grid, Dimension::Px, Track};

    fn rect_of(b: &BuildResult, id: &str) -> Rect {
        b.hit_regions
            .iter()
            .find(|r| r.id.as_deref() == Some(id))
            .unwrap_or_else(|| panic!("{id} が hit_regions に居ない"))
            .rect
    }

    fn cell(id: &str) -> Element {
        div().id(id)
    }

    /// 固定 + fr の 2 列。 サイドバーと本文という、 grid が無かったせいで
    /// flex の `grow` に読み替えていた形がそのまま書けること。
    #[test]
    fn a_fixed_column_and_a_flexible_one_split_the_width() {
        let root = grid()
            .w(Px(1000.0))
            .h(Px(200.0))
            .grid_cols([Track::px(240.0), Track::fr(1.0)])
            .children([cell("side"), cell("main")]);
        let b = build_tree(&root, 1000.0, 200.0);

        let side = rect_of(&b, "side");
        let main = rect_of(&b, "main");
        assert_eq!(side.size.width, 240.0);
        assert_eq!(main.size.width, 760.0, "余りは fr が全部取る");
        assert_eq!(main.origin.x, 240.0, "2 列目は 1 列目の右から始まる");
        // 行は 1 本しか無いので、 どちらも全高。
        assert_eq!(side.size.height, 200.0);
    }

    /// `gap` が列の間に入り、 fr の取り分から引かれること。 ここを間違えると
    /// 合計幅がコンテナを超えて、 一番右の列が見切れる。
    #[test]
    fn the_gap_is_taken_out_of_the_flexible_tracks() {
        let root = grid()
            .w(Px(320.0))
            .h(Px(100.0))
            .gap(20.0)
            .grid_cols(Track::repeat(3, Track::fr(1.0)))
            .children([cell("a"), cell("b"), cell("c")]);
        let b = build_tree(&root, 320.0, 100.0);

        // 320 - (20 * 2) = 280 を 3 等分。 taffy は座標を整数に丸めるので、
        // 93.33 は 93 / 94 に散る。 1px の許容はその丸めぶん。
        for id in ["a", "b", "c"] {
            let r = rect_of(&b, id);
            assert!(
                (r.size.width - 280.0 / 3.0).abs() <= 1.0,
                "{id} の幅が {} — gap を引いた 3 等分ではない",
                r.size.width
            );
        }
        let c = rect_of(&b, "c");
        assert!(
            c.origin.x + c.size.width <= 320.0 + 0.5,
            "右端が {} でコンテナ (320) をはみ出している",
            c.origin.x + c.size.width
        );
    }

    /// `col_span` が実際に列をまたぐこと。 テーブル風の見出し行がこれ 1 つで
    /// 書けるかどうかが、 grid を入れた理由の半分。
    #[test]
    fn col_span_covers_multiple_tracks() {
        let root = grid()
            .w(Px(300.0))
            .h(Px(200.0))
            .grid_cols(Track::repeat(3, Track::fr(1.0)))
            .children([cell("header").col_span(3), cell("x"), cell("y"), cell("z")]);
        let b = build_tree(&root, 300.0, 200.0);

        let header = rect_of(&b, "header");
        assert_eq!(header.size.width, 300.0, "3 列ぶん = 全幅");

        // 残りは自動配置で 2 行目へ落ちる。
        let x = rect_of(&b, "x");
        assert_eq!(x.size.width, 100.0);
        assert!(x.origin.y > header.origin.y, "はみ出した子は次の行に置かれる");
    }

    /// `Track::minmax(px, fr)` — 最低幅を保証しつつ余りを分ける、 レスポンシブな
    /// カード並べの定番。 コンテナが狭いときに下限が効くこと。
    #[test]
    fn minmax_keeps_the_lower_bound() {
        let root = grid()
            .w(Px(200.0))
            .h(Px(100.0))
            .grid_cols(Track::repeat(3, Track::minmax(Track::px(120.0), Track::fr(1.0))))
            .children([cell("a"), cell("b"), cell("c")]);
        let b = build_tree(&root, 200.0, 100.0);

        // 3 * 120 = 360 > 200 なので、 下限が勝ってはみ出す (CSS と同じ挙動)。
        for id in ["a", "b", "c"] {
            assert_eq!(rect_of(&b, id).size.width, 120.0, "{id} が下限 120px を割った");
        }
    }

    /// 行方向の指定も効くこと。 列だけ実装して行を忘れる、 が起きていないか。
    #[test]
    fn rows_can_be_sized_too() {
        let root = grid()
            .w(Px(100.0))
            .h(Px(300.0))
            .grid_cols([Track::fr(1.0)])
            .grid_rows([Track::px(50.0), Track::fr(1.0)])
            .children([cell("top"), cell("rest")]);
        let b = build_tree(&root, 100.0, 300.0);

        assert_eq!(rect_of(&b, "top").size.height, 50.0);
        assert_eq!(rect_of(&b, "rest").size.height, 250.0);
        assert_eq!(rect_of(&b, "rest").origin.y, 50.0);
    }
}

#[cfg(test)]
mod align_tests {
    use super::*;
    use crate::element::{div, AlignContent, Dimension::Px};

    fn rect_of(b: &BuildResult, id: &str) -> Rect {
        b.hit_regions
            .iter()
            .find(|r| r.id.as_deref() == Some(id))
            .unwrap_or_else(|| panic!("{id} が hit_regions に居ない"))
            .rect
    }

    /// 親が `items_center()` でも、 `self_stretch()` を付けた子だけは伸びる。
    ///
    /// これが無かったので、 1 個だけ例外にしたい子を**別の入れ物で包んで
    /// 逃がす**しかなかった。 包むと木が 1 段深くなり、 id とスクロールの
    /// 対応もずれる。
    #[test]
    fn one_child_can_opt_out_of_the_parents_alignment() {
        let root = div()
            .w(Px(300.0))
            .h(Px(200.0))
            .items_center()
            .children([
                div().id("follows").w(Px(50.0)).h(Px(40.0)),
                div().id("opts-out").w(Px(50.0)).self_stretch(),
            ]);
        let b = build_tree(&root, 300.0, 200.0);

        assert_eq!(rect_of(&b, "follows").size.height, 40.0, "親に従う子は自分の高さ");
        assert_eq!(
            rect_of(&b, "opts-out").size.height,
            200.0,
            "self_stretch した子だけ全高に伸びる"
        );
    }

    /// `self_start` / `self_end` が交差軸の端に寄せること。
    #[test]
    fn self_start_and_self_end_pin_to_the_edges() {
        let root = div()
            .w(Px(300.0))
            .h(Px(200.0))
            .items_center()
            .children([
                div().id("top").w(Px(50.0)).h(Px(40.0)).self_start(),
                div().id("bottom").w(Px(50.0)).h(Px(40.0)).self_end(),
            ]);
        let b = build_tree(&root, 300.0, 200.0);

        assert_eq!(rect_of(&b, "top").origin.y, 0.0);
        assert_eq!(rect_of(&b, "bottom").origin.y, 160.0, "下端 = 200 - 40");
    }

    /// `aspect(ratio)` — 片方の辺から比でもう片方が決まること。
    ///
    /// **交差軸が stretch だと比は効かない。** flex_col の既定は
    /// `align_items: stretch` で、 子の幅は親いっぱいに決められてしまう。
    /// 決まった辺が 2 つあれば比の出番は無い (CSS と同じ)。 高さから幅を
    /// 出したいなら stretch を外すこと — ここでは `self_start()`。
    #[test]
    fn aspect_ratio_derives_the_other_side() {
        let root = div().w(Px(320.0)).h(Px(400.0)).flex_col().children([
            div().id("wide").w(Px(320.0)).aspect(16.0 / 9.0),
            div().id("square").h(Px(40.0)).aspect(1.0).self_start(),
            div().id("stretched").h(Px(40.0)).aspect(1.0),
        ]);
        let b = build_tree(&root, 320.0, 400.0);

        let wide = rect_of(&b, "wide");
        assert!(
            (wide.size.height - 180.0).abs() <= 1.0,
            "320 幅の 16:9 は 180 のはずが {}",
            wide.size.height
        );
        assert_eq!(rect_of(&b, "square").size.width, 40.0, "高さ 40 の 1:1 は幅 40");
        assert_eq!(
            rect_of(&b, "stretched").size.width,
            320.0,
            "stretch が幅を決めた時点で比の出番は無い"
        );
    }

    /// 折り返した**行**が `align_content` で配られること。 これが無いと、
    /// wrap したタグ列が上に詰まったまま縦位置を動かせない。
    #[test]
    fn wrapped_lines_are_distributed_by_align_content() {
        let row = |id: &str| div().id(id).w(Px(60.0)).h(Px(20.0));
        let make = |ac| {
            div()
                .w(Px(100.0))
                .h(Px(200.0))
                .wrap()
                .align_content(ac)
                .children([row("a"), row("b")])
        };

        // 幅 100 に 60px を 2 つ → 2 行に折り返す。
        let start = build_tree(&make(AlignContent::Start), 100.0, 200.0);
        let end = build_tree(&make(AlignContent::End), 100.0, 200.0);

        assert_eq!(rect_of(&start, "a").origin.y, 0.0, "Start は上に詰まる");
        assert!(
            rect_of(&end, "b").origin.y > rect_of(&start, "b").origin.y,
            "End は下に寄る"
        );
    }
}

#[cfg(test)]
mod text_style_tests {
    use super::*;
    use crate::element::{div, text, Dimension::Px, TextAlign};

    fn text_draws(b: &BuildResult) -> Vec<&TextDraw> {
        b.render_list
            .commands
            .iter()
            .filter_map(|c| match c {
                RenderCommand::Text(t) => Some(t),
                _ => None,
            })
            .collect()
    }

    /// `text_align` / `italic` が描画コマンドまで届くこと。
    ///
    /// builder と型だけ足して描画に繋がっていない、 がこのリポジトリの定番の
    /// 失敗なので、 `Element` の端ではなく `RenderList` の側で見る。
    #[test]
    fn text_align_and_italic_reach_the_render_list() {
        let root = div()
            .w(Px(400.0))
            .h(Px(100.0))
            .flex_col()
            .child(text("hello").text_center().italic());
        let b = build_tree(&root, 400.0, 100.0);

        let t = text_draws(&b);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].typo.align, TextAlign::Center);
        assert!(t[0].typo.italic);
    }

    /// **揃えるには幅が要る。** flex_col の既定 (`align_items: stretch`) では
    /// テキストが親いっぱいに伸びるので、 そのまま `text_center()` が効く。
    ///
    /// 逆に flex_row では中身なりの幅しか無く、 揃える余白が生まれない。
    /// 「効かない」と言われたときに最初に疑う場所なので、 差を固定しておく。
    #[test]
    fn a_column_gives_text_room_to_align_but_a_row_does_not() {
        let col = build_tree(
            &div().w(Px(400.0)).h(Px(100.0)).flex_col().child(text("hi")),
            400.0,
            100.0,
        );
        let row = build_tree(
            &div().w(Px(400.0)).h(Px(100.0)).flex_row().child(text("hi")),
            400.0,
            100.0,
        );

        let col_w = text_draws(&col)[0].max_width;
        let row_w = text_draws(&row)[0].max_width;
        assert_eq!(col_w, 400.0, "縦並びではテキストが親幅まで伸びる");
        assert!(
            row_w < 400.0,
            "横並びでは中身なりの幅 ({row_w}) — 揃える余白が無い"
        );
    }
}

#[cfg(test)]
mod layer_tests {
    use super::*;
    use crate::element::{div, text, Dimension::Px, Overflow};
    use crate::Color;

    const RED: Color = Color::new(1.0, 0.0, 0.0, 1.0);
    const GREEN: Color = Color::new(0.0, 1.0, 0.0, 1.0);

    /// 層を上げた要素 (と子孫) は層 0 の後に別のリストで描かれ、先にクリックを取る。
    #[test]
    fn raised_layer_draws_after_base_and_picks_first() {
        let root = div().w(Px(200.0)).h(Px(200.0)).children([
            div().id("low").w(Px(100.0)).h(Px(100.0)).bg(RED).child(text("下の文字")),
            div().id("high").pos(0.0, 0.0).w(Px(100.0)).h(Px(100.0)).bg(GREEN).layer(1).child(text("上の文字")),
        ]);
        let b = build_tree(&root, 200.0, 200.0);
        let base_texts: Vec<_> = b.render_list.commands.iter().filter_map(|c| match c {
            RenderCommand::Text(t) => Some(t.content.to_string()),
            _ => None,
        }).collect();
        assert_eq!(base_texts, vec!["下の文字"]);
        assert_eq!(b.layer_lists.len(), 1);
        assert_eq!(b.layer_lists[0].0, 1);
        assert!(b.layer_lists[0].1.rects().any(|r| r.fill_color == GREEN), "上の層に緑の地");
        assert!(b.all_commands().any(|c| matches!(c, RenderCommand::Text(t) if &*t.content == "上の文字")));
        // 書いた順では high が後だが、そもそも層が上なので先に取る。層を上げた要素が先に書かれていても同じ
        let root2 = div().w(Px(200.0)).h(Px(200.0)).children([
            div().id("high").pos(0.0, 0.0).w(Px(100.0)).h(Px(100.0)).bg(GREEN).layer(1),
            div().id("low").pos(0.0, 0.0).w(Px(100.0)).h(Px(100.0)).bg(RED),
        ]);
        let b2 = build_tree(&root2, 200.0, 200.0);
        assert_eq!(b2.hit_regions[0].id.as_deref(), Some("high"), "上の層が先にクリックを取る");
    }

    /// 切り抜く祖先の中で層を上げても、祖先の切り抜きはその層にも効く。
    #[test]
    fn ancestor_clip_carries_into_the_raised_layer() {
        let root = div().w(Px(200.0)).h(Px(200.0)).child(
            div().w(Px(50.0)).h(Px(50.0)).overflow(Overflow::Hidden).child(
                div().w(Px(150.0)).h(Px(150.0)).bg(GREEN).layer(2),
            ),
        );
        let b = build_tree(&root, 200.0, 200.0);
        let (n, list) = &b.layer_lists[0];
        assert_eq!(*n, 2);
        assert!(matches!(list.commands.first(), Some(RenderCommand::PushClip(r)) if r.size.width <= 50.0 && r.size.height <= 50.0), "{:?}", list.commands.first());
        assert!(matches!(list.commands.last(), Some(RenderCommand::PopClip)));
    }

    /// 何も描かない要素の層上げは、層を作らない (切り抜きだけの空の層で GPU に余計に出さない)。
    #[test]
    fn invisible_raised_element_makes_no_layer() {
        let root = div().w(Px(200.0)).h(Px(200.0)).overflow(Overflow::Hidden).child(
            div().w(Px(0.0)).h(Px(0.0)).overflow(Overflow::Hidden).layer(1).child(
                div().w(Px(50.0)).h(Px(50.0)).bg(GREEN),
            ),
        );
        let b = build_tree(&root, 200.0, 200.0);
        assert!(b.layer_lists.is_empty(), "{:?}", b.layer_lists);
    }

    /// 層 1 以上を寄せると、中身は層 0 の後ろに付く (1 層でしか描かない経路用)。
    #[test]
    fn flatten_keeps_content() {
        let root = div().w(Px(100.0)).h(Px(100.0)).children([
            div().w(Px(50.0)).h(Px(50.0)).bg(RED),
            div().w(Px(50.0)).h(Px(50.0)).bg(GREEN).layer(3),
        ]);
        let mut b = build_tree(&root, 100.0, 100.0);
        b.flatten_layers();
        assert!(b.layer_lists.is_empty());
        let colors: Vec<_> = b.render_list.rects().map(|r| r.fill_color).collect();
        assert_eq!(colors, vec![RED, GREEN]);
    }
}

#[cfg(test)]
mod z_index_tests {
    use super::*;
    use crate::element::{div, Dimension::Px};
    use crate::Color;

    fn painted_order(b: &BuildResult) -> Vec<Color> {
        b.render_list.rects().map(|r| r.fill_color).collect()
    }

    const RED: Color = Color::new(1.0, 0.0, 0.0, 1.0);
    const GREEN: Color = Color::new(0.0, 1.0, 0.0, 1.0);

    /// 既定 (z 無し) では書いた順。 後ろに書いたものが手前。
    #[test]
    fn without_z_the_later_sibling_is_on_top() {
        let root = div().w(Px(100.0)).h(Px(100.0)).child(
            div().w(Px(100.0)).h(Px(100.0)).children([
                div().id("first").w(Px(50.0)).h(Px(50.0)).bg(RED),
                div().id("second").w(Px(50.0)).h(Px(50.0)).bg(GREEN),
            ]),
        );
        let b = build_tree(&root, 100.0, 100.0);

        let order = painted_order(&b);
        assert_eq!(order, vec![RED, GREEN], "書いた順に描かれる");
        assert_eq!(
            b.hit_regions[0].id.as_deref(),
            Some("second"),
            "手前の要素が先にクリックを取る"
        );
    }

    /// `z()` が描画順を**実際に**入れ替えること。
    #[test]
    fn a_higher_z_sibling_paints_last() {
        let root = div().w(Px(100.0)).h(Px(100.0)).child(
            div().w(Px(100.0)).h(Px(100.0)).children([
                div().id("first").w(Px(50.0)).h(Px(50.0)).bg(RED).z(5),
                div().id("second").w(Px(50.0)).h(Px(50.0)).bg(GREEN),
            ]),
        );
        let b = build_tree(&root, 100.0, 100.0);

        assert_eq!(painted_order(&b), vec![GREEN, RED], "z の大きい方が後に描かれる");
    }

    /// **描画順とクリック順が一致すること。** ここがずれると「見えている方を
    /// 押したのに下の要素が反応する」という、 最も気づきにくい壊れ方をする。
    #[test]
    fn the_topmost_painted_sibling_is_also_the_one_that_gets_clicked() {
        let overlapping = |z_first: i32| {
            div().w(Px(100.0)).h(Px(100.0)).child(
                div().w(Px(100.0)).h(Px(100.0)).children([
                    // 完全に重なる 2 枚。
                    div().id("first").absolute().pos(0.0, 0.0).w(Px(50.0)).h(Px(50.0)).z(z_first),
                    div().id("second").absolute().pos(0.0, 0.0).w(Px(50.0)).h(Px(50.0)),
                ]),
            )
        };

        let normal = build_tree(&overlapping(0), 100.0, 100.0);
        assert_eq!(
            normal.hit_region_at(10.0, 10.0).and_then(|r| r.id.as_deref()),
            Some("second"),
            "z が同じなら後に書いた方"
        );

        let lifted = build_tree(&overlapping(5), 100.0, 100.0);
        assert_eq!(
            lifted.hit_region_at(10.0, 10.0).and_then(|r| r.id.as_deref()),
            Some("first"),
            "z で持ち上げた方がクリックを取る"
        );
    }

    /// 負の値で背面へ送れること。 そして**部分木ごと**動くこと — 子だけ
    /// 置き去りになると、 親の背面に子が浮くという壊れ方をする。
    #[test]
    fn a_negative_z_sends_the_whole_subtree_behind() {
        let root = div().w(Px(100.0)).h(Px(100.0)).child(
            div().w(Px(100.0)).h(Px(100.0)).children([
                div()
                    .w(Px(50.0))
                    .h(Px(50.0))
                    .bg(RED)
                    .z(-1)
                    .child(div().w(Px(10.0)).h(Px(10.0)).bg(RED)),
                div().w(Px(50.0)).h(Px(50.0)).bg(GREEN),
            ]),
        );
        let b = build_tree(&root, 100.0, 100.0);

        // 赤い親 → 赤い子 → 緑。 部分木がまとまって前に出ている。
        assert_eq!(painted_order(&b), vec![RED, RED, GREEN]);
    }

    /// `z` を書いても親は飛び越えない (CSS の重なり文脈と同じ)。 この制約は
    /// クリップを壊さないための意図的なもので、 破れたら
    /// `overflow_hidden` の外に描かれる要素が生まれる。
    #[test]
    fn z_does_not_escape_the_parent() {
        let root = div().w(Px(100.0)).h(Px(100.0)).flex_col().children([
            div()
                .w(Px(100.0))
                .h(Px(50.0))
                .child(div().w(Px(50.0)).h(Px(50.0)).bg(RED).z(999)),
            div().w(Px(100.0)).h(Px(50.0)).bg(GREEN),
        ]);
        let b = build_tree(&root, 100.0, 100.0);

        assert_eq!(
            painted_order(&b),
            vec![RED, GREEN],
            "z(999) でも親が先なので、 親の後に来る兄弟の下のまま"
        );
    }
}

#[cfg(test)]
mod overlay_content_tests {
    //! **地を塗っていない層は矩形を 1 つも出さない。**
    //!
    //! これ自体は正しい (塗る物が無いので描く矩形も無い)。問題は、レンダラが
    //! 「この層に描く物があるか」を矩形の数で判定していたこと。画像だけ /
    //! 文字だけの overlay が丸ごと落ち、しかも入力も callback も正しく動くので
    //! 「絵だけが出ない」という掴みにくい壊れ方をした
    //! ([#44](https://github.com/Mutafika/sabitori/issues/44))。
    //!
    //! ここで固定するのはその前提 — 矩形の数は中身の有無の代わりにならない。

    use super::*;
    use crate::element::{div, image, text, ImageData, Px};

    fn counts(root: &Element) -> (usize, usize, usize) {
        let built = build_tree(root, 800.0, 600.0);
        let mut rects = 0;
        let mut images = 0;
        let mut texts = 0;
        for cmd in &built.render_list.commands {
            match cmd {
                RenderCommand::Rect(_) => rects += 1,
                RenderCommand::Image(_) => images += 1,
                RenderCommand::Text(_) => texts += 1,
                _ => {}
            }
        }
        (rects, images, texts)
    }

    fn a_pixel() -> ImageData {
        ImageData::new(vec![255, 0, 0, 255], 1, 1)
    }

    /// ドラッグゴーストが消えていた形そのもの。
    #[test]
    fn an_image_only_layer_emits_no_rect() {
        let root = div()
            .w(Px(96.0))
            .h(Px(96.0))
            .children([image("ghost", a_pixel()).w(Px(96.0)).h(Px(96.0))]);
        let (rects, images, _) = counts(&root);
        assert_eq!(rects, 0, "地を塗っていない div は矩形を出さない");
        assert_eq!(images, 1, "しかし描く物はある");
    }

    /// 文字だけの overlay も同じ。
    #[test]
    fn a_text_only_layer_emits_no_rect() {
        let root = div().w(Px(200.0)).h(Px(40.0)).children([text("運搬中")]);
        let (rects, _, texts) = counts(&root);
        assert_eq!(rects, 0);
        assert_eq!(texts, 1);
    }

    /// **ツールチップとコンテキストメニューが無事だった理由。**
    /// たまたま両方とも地を塗っていたので、矩形が出て層が開いた。
    #[test]
    fn a_background_is_what_produced_a_rect() {
        let root = div()
            .w(Px(96.0))
            .h(Px(96.0))
            .bg(crate::Color::new(0.1, 0.1, 0.1, 1.0))
            .children([image("ghost", a_pixel()).w(Px(96.0)).h(Px(96.0))]);
        let (rects, images, _) = counts(&root);
        assert_eq!(rects, 1, "地を塗ると矩形が出る — これが回避策になっていた");
        assert_eq!(images, 1);
    }

    /// 本当に何も無い層は、矩形も中身も 0。
    #[test]
    fn an_empty_layer_has_neither() {
        let (rects, images, texts) = counts(&div().w(Px(10.0)).h(Px(10.0)));
        assert_eq!((rects, images, texts), (0, 0, 0));
    }
}


#[cfg(test)]
mod anchor_tests {
    //! **浮かせる要素を、別の要素の箱に貼り付ける** ([#75] の 4)。
    //!
    //! ドロップダウンを「トリガーの下」に出すには相手の画面上の位置が要る。
    //! これまでは 1 フレーム前のビルド結果から矩形を拾ってアプリが覚える形
    //! しか無く、**開いた最初のフレームだけ位置がずれた**。ここで固定するのは
    //! 「同じフレームで正しい位置に出る」こと。
    //!
    //! [#75]: https://github.com/Mutafika/sabitori/issues/75

    use super::*;
    use crate::element::{div, Placement, Px};

    /// トリガー (`w=120, h=32`) を画面の (40, 100) に置き、その下にメニューを出す。
    fn scene(placement: Placement, trigger_top: f32, menu_h: f32) -> BuildResult {
        let root = div()
            .w(Px(400.0))
            .h(Px(300.0))
            .child(
                div()
                    .id("trigger")
                    .pos(40.0, trigger_top)
                    .w(Px(120.0))
                    .h(Px(32.0)),
            )
            .child(
                div()
                    .id("menu")
                    .overlay()
                    .anchor_to("trigger", placement)
                    .w(Px(200.0))
                    .h(Px(menu_h)),
            );
        build_tree(&root, 400.0, 300.0)
    }

    #[test]
    fn a_menu_opens_right_under_its_trigger() {
        let b = scene(Placement::Below, 100.0, 80.0);
        let menu = b.region_rect("menu").expect("メニューが出ていない");
        assert_eq!(menu.origin.x, 40.0, "トリガーの左に揃うこと");
        assert_eq!(menu.origin.y, 100.0 + 32.0 + 4.0, "下に隙間 4px で出ること");
    }

    /// **下に収まらなければ上に開く。** 画面の下端にあるトリガーで、
    /// メニューが画面外に消えないこと。
    #[test]
    fn a_menu_flips_above_when_it_would_fall_off_the_bottom() {
        let b = scene(Placement::Below, 250.0, 80.0);
        let menu = b.region_rect("menu").unwrap();
        assert_eq!(menu.origin.y, 250.0 - 4.0 - 80.0, "上に折り返すこと");
        assert!(menu.origin.y >= 0.0);
    }

    /// 上に開く指定でも、上に収まらなければ下へ。
    #[test]
    fn above_flips_down_when_there_is_no_room_up_there() {
        let b = scene(Placement::Above, 10.0, 80.0);
        let menu = b.region_rect("menu").unwrap();
        assert_eq!(menu.origin.y, 10.0 + 32.0 + 4.0);
    }

    /// 横に出す指定 (サブメニュー)。
    #[test]
    fn right_placement_opens_beside_the_trigger() {
        let root = div().w(Px(400.0)).h(Px(300.0))
            .child(div().id("row").pos(40.0, 100.0).w(Px(120.0)).h(Px(32.0)))
            .child(
                div().id("sub").overlay()
                    .anchor_to("row", Placement::Right)
                    .w(Px(150.0)).h(Px(60.0)),
            );
        let b = build_tree(&root, 400.0, 300.0);
        let sub = b.region_rect("sub").unwrap();
        assert_eq!(sub.origin.x, 40.0 + 120.0 + 4.0);
        assert_eq!(sub.origin.y, 100.0, "上辺が揃うこと");
    }

    /// **トリガーと同じ幅にできる。** 幅はレイアウトを決めてから分かるので、
    /// 揃えるにはもう一度測り直す必要がある。
    #[test]
    fn match_width_makes_the_menu_as_wide_as_the_trigger() {
        let root = div().w(Px(400.0)).h(Px(300.0))
            .child(div().id("trigger").pos(40.0, 50.0).w(Px(173.0)).h(Px(32.0)))
            .child(
                div().id("menu").overlay()
                    .anchor_to("trigger", Placement::Below)
                    .anchor_match_width()
                    .h(Px(80.0)),
            );
        let b = build_tree(&root, 400.0, 300.0);
        let menu = b.region_rect("menu").unwrap();
        assert_eq!(menu.size.width, 173.0);
        assert_eq!(menu.origin.x, 40.0);
    }

    /// **中身も一緒に動く。** 位置だけずらして子が置いていかれると、
    /// 枠だけが正しい場所に出て文字が元の位置に残る。
    #[test]
    fn the_contents_move_with_the_anchored_box() {
        let root = div().w(Px(400.0)).h(Px(300.0))
            .child(div().id("trigger").pos(40.0, 100.0).w(Px(120.0)).h(Px(32.0)))
            .child(
                div().id("menu").overlay()
                    .anchor_to("trigger", Placement::Below)
                    .w(Px(200.0)).h(Px(80.0))
                    .child(div().id("item").w(Px(200.0)).h(Px(30.0))),
            );
        let b = build_tree(&root, 400.0, 300.0);
        let item = b.region_rect("item").expect("項目が出ていない");
        assert_eq!(item.origin.y, 100.0 + 32.0 + 4.0);
        assert_eq!(item.origin.x, 40.0);
    }

    /// **相手が居なければ何も起きない。** 前フレームの位置に飛ぶより、
    /// 書いたとおりに出るほうが原因を追える。
    #[test]
    fn an_unknown_anchor_leaves_the_element_where_it_was_written() {
        let root = div().w(Px(400.0)).h(Px(300.0)).child(
            div().id("menu").overlay()
                .anchor_to("居ない", Placement::Below)
                .pos(7.0, 9.0)
                .w(Px(50.0)).h(Px(50.0)),
        );
        let b = build_tree(&root, 400.0, 300.0);
        let menu = b.region_rect("menu").unwrap();
        assert_eq!((menu.origin.x, menu.origin.y), (7.0, 9.0));
    }

    /// **スクロールした一覧の中のトリガーにも追随する。**
    /// 行が上へ流れた分だけメニューも上がること。
    #[test]
    fn an_anchor_inside_a_scrolled_list_follows_the_row() {
        let rows: Vec<Element> = (0..20)
            .map(|i| div().id(format!("row-{i}")).w(Px(300.0)).h(Px(40.0)))
            .collect();
        let root = div().w(Px(400.0)).h(Px(300.0))
            .child(
                div().id("list").scroll_manual(0.0, 120.0)
                    .w(Px(300.0)).h(Px(200.0)).flex_col()
                    .children(rows),
            )
            .child(
                div().id("menu").overlay()
                    .anchor_to("row-5", Placement::Below)
                    .w(Px(150.0)).h(Px(40.0)),
            );
        let b = build_tree(&root, 400.0, 300.0);
        let row = b.region_rect("row-5").expect("行が見えていない");
        let menu = b.region_rect("menu").unwrap();
        assert_eq!(
            menu.origin.y,
            row.origin.y + row.size.height + 4.0,
            "スクロール量を足し忘れると、メニューだけ元の位置に残る"
        );
    }
}

#[cfg(test)]
mod sticky_tests {
    //! **スクロールしても置いていかれない列・行** ([#75] の 2)。
    //!
    //! ガントチャートで車両名の列を固定し、時間軸だけ横に流す。これが無いと
    //! 左右 2 枚の表に割るしかなく、**行の高さが中身で変わる表では高さを
    //! 揃えられない**。
    //!
    //! [#75]: https://github.com/Mutafika/sabitori/issues/75

    use super::*;
    use crate::element::{div, Px};

    /// 車両名 (固定) + 時間軸 (流れる) の 1 行を 3 行ぶん。
    fn gantt(scroll_x: f32) -> BuildResult {
        let rows: Vec<Element> = (0..3)
            .map(|i| {
                div().flex_row().w(Px(1200.0)).h(Px(40.0)).children([
                    div().id(format!("name-{i}")).sticky_x().w(Px(160.0)).h(Px(40.0)),
                    div().id(format!("bar-{i}")).w(Px(1040.0)).h(Px(40.0)),
                ])
            })
            .collect();
        let root = div().w(Px(600.0)).h(Px(300.0)).child(
            div()
                .id("gantt")
                .scroll_manual(scroll_x, 0.0)
                .w(Px(600.0))
                .h(Px(300.0))
                .flex_col()
                .children(rows),
        );
        build_tree(&root, 600.0, 300.0)
    }

    #[test]
    fn a_sticky_column_stays_put_while_the_rest_scrolls() {
        let at0 = gantt(0.0);
        let name0 = at0.region_rect("name-0").unwrap();
        let bar0 = at0.region_rect("bar-0").unwrap();

        // 100px 流す (当たり判定は入れ物で切られるので、左端を割らない量で見る)。
        let at100 = gantt(100.0);
        let name = at100.region_rect("name-0").expect("名前の列が消えた");
        let bar = at100.region_rect("bar-0").expect("時間軸が消えた");

        assert_eq!(name.origin.x, name0.origin.x, "固定した列が流れている");
        assert_eq!(bar.origin.x, bar0.origin.x - 100.0, "時間軸が流れていない");
    }

    /// **固定した列は、流れてくる中身の上に来る。** 下になると、通り過ぎる
    /// バーに隠れて読めなくなる。
    #[test]
    fn a_sticky_column_paints_over_the_scrolling_content() {
        let root = div().w(Px(600.0)).h(Px(100.0)).child(
            div().id("g").scroll_manual(200.0, 0.0).w(Px(600.0)).h(Px(100.0)).child(
                div().flex_row().w(Px(1200.0)).h(Px(40.0)).children([
                    div().id("name").sticky_x().w(Px(160.0)).h(Px(40.0)).bg(Color::WHITE),
                    div().id("bar").w(Px(1040.0)).h(Px(40.0)).bg(Color::BLACK),
                ]),
            ),
        );
        let b = build_tree(&root, 600.0, 100.0);
        // 先に書いた列が後から描かれる = 手前。
        let order: Vec<Color> = b
            .render_list
            .commands
            .iter()
            .filter_map(|c| match c {
                RenderCommand::Rect(r) if r.fill_color.a > 0.0 => Some(r.fill_color),
                _ => None,
            })
            .collect();
        assert_eq!(
            order.last().copied(),
            Some(Color::WHITE),
            "固定した列が先に描かれている (バーの下に隠れる)"
        );
    }

    /// **縦に留まる見出し行。** スクロールで消えないこと (間引かれないこと)。
    #[test]
    fn a_sticky_header_row_survives_scrolling_past_it() {
        let mut rows: Vec<Element> =
            vec![div().id("head").sticky_y().w(Px(400.0)).h(Px(32.0))];
        rows.extend(
            (0..40).map(|i| div().id(format!("row-{i}")).w(Px(400.0)).h(Px(32.0))),
        );
        let root = div().w(Px(400.0)).h(Px(200.0)).child(
            div()
                .id("list")
                .scroll_manual(0.0, 600.0)
                .w(Px(400.0))
                .h(Px(200.0))
                .flex_col()
                .children(rows),
        );
        let b = build_tree(&root, 400.0, 200.0);
        let head = b.region_rect("head").expect("見出しが消えた");
        assert_eq!(head.origin.y, 0.0, "見出しが上へ流れている");
    }

    /// 入れ子になっていても、留まる相手は**いちばん近い切る入れ物**。
    #[test]
    fn sticky_pins_to_the_nearest_scroll_container() {
        let root = div().w(Px(600.0)).h(Px(200.0)).child(
            div().id("outer").scroll_manual(100.0, 0.0).w(Px(600.0)).h(Px(200.0)).child(
                // 行 (切らない入れ物) を挟む。
                div().flex_row().w(Px(1200.0)).h(Px(40.0)).child(
                    div().id("pinned").sticky_x().w(Px(100.0)).h(Px(40.0)),
                ),
            ),
        );
        let b = build_tree(&root, 600.0, 200.0);
        assert_eq!(
            b.region_rect("pinned").unwrap().origin.x,
            0.0,
            "間に入れ物を挟むと留まらない"
        );
    }
}

#[cfg(test)]
mod color_span_tests {
    //! **文字ごとの前景色** ([#78])。
    //!
    //! 狙いは「1 行 1 要素のまま色が変わる」こと。要素が増えていないことと、
    //! 指定した範囲がそのまま描画命令まで届いていることを見る。
    //!
    //! [#78]: https://github.com/Mutafika/sabitori/issues/78

    use super::*;
    use crate::element::{div, text, ColorSpan, Px};

    const RED: Color = Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 };
    const BLUE: Color = Color { r: 0.0, g: 0.0, b: 1.0, a: 1.0 };

    fn texts(root: &Element) -> Vec<TextDraw> {
        build_tree(root, 400.0, 100.0)
            .render_list
            .commands
            .iter()
            .filter_map(|c| match c {
                RenderCommand::Text(t) => Some(t.clone()),
                _ => None,
            })
            .collect()
    }

    /// **1 要素のまま**、範囲と色が描画命令まで届く。
    #[test]
    fn a_colored_line_stays_one_text_draw() {
        let root = div().w(Px(400.0)).h(Px(40.0)).child(
            text("ls -la")
                .color(BLUE)
                .color_spans([(0..2, RED)]),
        );
        let drawn = texts(&root);
        assert_eq!(drawn.len(), 1, "1 行が複数の描画命令に割れている");

        let spans = drawn[0].color_spans.as_ref().expect("スパンが落ちている");
        assert_eq!(&**spans, &[ColorSpan { start: 0, end: 2, color: RED }]);
        assert_eq!(drawn[0].color, BLUE, "既定の色は残ること");
    }

    /// 書かなければ `None` (単色の文字が余計なものを持たない)。
    #[test]
    fn plain_text_carries_no_spans() {
        let root = div().w(Px(400.0)).h(Px(40.0)).child(text("ls -la").color(BLUE));
        assert!(texts(&root)[0].color_spans.is_none());
    }

    /// 空の指定も `None` に畳む (毎フレーム空 `Vec` を運ばない)。
    #[test]
    fn an_empty_span_list_folds_to_nothing() {
        let root = div().w(Px(400.0)).h(Px(40.0)).child(
            text("ls -la").color_spans(Vec::<ColorSpan>::new()),
        );
        assert!(texts(&root)[0].color_spans.is_none());
    }

    /// **`gradient_text` が 1 要素になった。** 以前は 1 文字 1 要素で、
    /// 端末のような画面では要素数がそのまま費用になっていた。
    #[test]
    fn gradient_text_is_a_single_element_now() {
        let el = crate::tui::gradient_text("虹色の文字", |i| {
            if i % 2 == 0 { RED } else { BLUE }
        });
        let root = div().w(Px(400.0)).h(Px(40.0)).child(el);
        let drawn = texts(&root);
        assert_eq!(drawn.len(), 1, "文字ごとに要素が割れている");

        let spans = drawn[0].color_spans.as_ref().expect("スパンが無い");
        assert_eq!(spans.len(), 5, "文字数ぶんの範囲が要る");
        // 日本語は 1 文字 3 バイト — バイト位置で持っていること。
        assert_eq!(spans[1].start, 3);
        assert_eq!(spans[1].end, 6);
    }
}

#[cfg(test)]
mod zero_size_probe_tests {
    use super::*;
    use crate::element::{div, Px};

    /// 高さ 0 の目印も probe に答える。塊の終わりの印・「ここへ飛ぶ」アンカーは
    /// 高さ 0 で置くのが普通で、以前は描くものが無いという理由で位置まで欠けていた。
    #[test]
    fn a_zero_height_marker_reports_its_position() {
        let root = div().w(Px(200.0)).h(Px(400.0)).flex_col().children([
            div().id("a").w(Px(200.0)).h(Px(120.0)).shrink(0.0),
            div().id("mark").w(Px(200.0)).h(Px(0.0)).shrink(0.0),
            div().id("b").w(Px(200.0)).h(Px(50.0)).shrink(0.0),
            // 画面の外（切られる側）の 0 高の印も同じく答える。
            div().h(Px(1000.0)).shrink(0.0),
            div().id("far").w(Px(200.0)).h(Px(0.0)).shrink(0.0),
        ]);
        let probes: std::collections::HashSet<String> =
            ["a", "mark", "b", "far"].iter().map(|s| s.to_string()).collect();
        let r = build_tree_probed(&root, 200.0, 400.0, &probes);
        assert_eq!(r.probe_positions.get("a"), Some(&0.0));
        assert_eq!(r.probe_positions.get("mark"), Some(&120.0));
        assert_eq!(r.probe_positions.get("b"), Some(&120.0));
        assert_eq!(r.probe_positions.get("far"), Some(&1170.0));
    }
}

/// はみ出しの検出 ([#95](https://github.com/Mutafika/sabitori/issues/95))。
#[cfg(test)]
mod overflow_tests {
    use super::*;
    use crate::element::{div, text, Dimension::Px};

    /// 幅 460 の子 2 つを、幅 600 の横一列に `.wrap()` 無しで並べる
    /// (sabitori-renta の車両一覧の絞り込み)。
    fn toolbar(wrap: bool) -> Element {
        let mut row = div().id("toolbar").w(Px(600.0)).h(Px(40.0)).flex_row();
        if wrap {
            row = row.wrap().h(Px(80.0));
        }
        div().w(Px(800.0)).h(Px(600.0)).child(row.children([
            div().id("search").w(Px(300.0)).h(Px(40.0)).shrink(0.0),
            div().w(Px(460.0)).h(Px(40.0)).shrink(0.0),
        ]))
    }

    #[test]
    fn a_row_that_does_not_wrap_reports_the_child_sticking_out() {
        let b = build_tree(&toolbar(false), 800.0, 600.0);
        assert_eq!(b.overflows.len(), 1, "{:?}", b.overflows);
        let o = &b.overflows[0];
        assert_eq!(o.path, "div[0] > #toolbar > div[1]");
        assert_eq!(o.id, None);
        assert_eq!(o.by, crate::Edges::new(0.0, 160.0, 0.0, 0.0));
        assert_eq!(o.rect, Rect::new(300.0, 0.0, 460.0, 40.0));
        assert_eq!(o.parent, Rect::new(0.0, 0.0, 600.0, 40.0));
    }

    #[test]
    fn the_same_row_with_wrap_reports_nothing() {
        let b = build_tree(&toolbar(true), 800.0, 600.0);
        assert!(b.overflows.is_empty(), "{:?}", b.overflows);
    }

    #[test]
    fn a_root_wider_than_the_window_is_reported_against_the_window() {
        let root = div().id("app").w(Px(1000.0)).h(Px(600.0));
        let b = build_tree(&root, 820.0, 600.0);
        assert_eq!(b.overflows.len(), 1);
        assert_eq!(b.overflows[0].path, "#app");
        assert_eq!(b.overflows[0].by, crate::Edges::new(0.0, 180.0, 0.0, 0.0));
    }

    /// 幅が小数になる `fr` の列でも、丸めの 1px は数えない (#104)。
    ///
    /// taffy は幅を「右端の累計を丸めた差」で、位置を「親からの位置を丸めた値」で
    /// 出す。丸めた位置を足し上げると、列の右端に寄せた子が親より 1px 出ることがある。
    #[test]
    fn rounding_in_fractional_grid_columns_is_not_an_overflow() {
        use crate::element::Track;
        let mut hits = Vec::new();
        for (w, pad) in (600..640).flat_map(|w| (1..10).map(move |p| (w as f32, 12.0 + p as f32 * 0.1))) {
            let row = || {
                div().flex_row().justify_between().children([
                    text("項目").w(Px(33.0)).h(Px(20.0)),
                    div().w(Px(7.0)).h(Px(20.0)),
                ])
            };
            let root = div().w(Px(w)).h(Px(400.0)).flex_col().px_pad(Px(pad)).child(
                div().grid().grid_cols(Track::repeat(3, Track::fr(1.0))).gap(17.0).children([
                    row(), row(), row(), row(), row(), row(),
                ]),
            );
            let b = build_tree(&root, w, 400.0);
            hits.extend(b.overflows.into_iter().map(|o| (w, pad, o.path, o.by)));
        }
        assert!(hits.is_empty(), "{} 件: {:?}", hits.len(), &hits[..hits.len().min(3)]);
    }

    /// 丸めを見なくなっても、1px を越える本物のはみ出しは拾う。
    #[test]
    fn a_real_overflow_of_two_pixels_is_still_reported() {
        let root = div().w(Px(400.0)).h(Px(100.0)).child(
            div().w(Px(100.5)).h(Px(20.0)).flex_row().child(div().w(Px(102.5)).h(Px(20.0)).shrink(0.0)),
        );
        let b = build_tree(&root, 400.0, 100.0);
        assert_eq!(b.overflows.len(), 1, "{:?}", b.overflows);
        assert!((b.overflows[0].by.right - 2.0).abs() < 1e-3, "{:?}", b.overflows[0].by);
    }

    /// 流す・切る入れ物の中身は、はみ出すのが仕事なので見ない。
    #[test]
    fn scroll_and_clip_containers_are_allowed_to_overflow() {
        let tall = || div().w(Px(100.0)).h(Px(900.0)).shrink(0.0);
        let root = div().w(Px(400.0)).h(Px(300.0)).flex_row().children([
            div().id("list").w(Px(200.0)).h(Px(300.0)).scroll("list").child(tall()),
            div().w(Px(200.0)).h(Px(300.0)).overflow_hidden().child(tall()),
        ]);
        let b = build_tree(&root, 400.0, 300.0);
        assert!(b.overflows.is_empty(), "{:?}", b.overflows);
    }

    /// 流れる中身の**さらに内側**で崩れたものは拾う。位置は流した分ずれる。
    #[test]
    fn a_break_inside_scrolled_content_is_still_found() {
        let row = div()
            .id("row")
            .w(Px(200.0))
            .h(Px(40.0))
            .flex_row()
            .shrink(0.0)
            .child(div().id("wide").w(Px(260.0)).h(Px(40.0)).shrink(0.0));
        let root = div().w(Px(400.0)).h(Px(300.0)).child(
            div()
                .w(Px(200.0))
                .h(Px(100.0))
                .flex_col()
                .scroll_manual(0.0, 30.0)
                .child(div().h(Px(60.0)).shrink(0.0))
                .child(row),
        );
        let b = build_tree(&root, 400.0, 300.0);
        assert_eq!(b.overflows.len(), 1, "{:?}", b.overflows);
        let o = &b.overflows[0];
        assert_eq!(o.id.as_deref(), Some("wide"));
        assert_eq!(o.by.right, 60.0);
        assert_eq!(o.rect.origin.y, 60.0 - 30.0, "流した分だけ上に出る");
        assert_eq!(o.clip, Some(Rect::new(0.0, 0.0, 200.0, 100.0)), "見えている範囲を持つ");
    }

    #[test]
    fn floating_and_marked_elements_are_not_reported() {
        let root = div().w(Px(400.0)).h(Px(300.0)).child(
            div().w(Px(100.0)).h(Px(100.0)).children([
                div().absolute().w(Px(300.0)).h(Px(20.0)),
                div().w(Px(300.0)).h(Px(20.0)).shrink(0.0).allow_overflow(),
            ]),
        );
        let b = build_tree(&root, 400.0, 300.0);
        assert!(b.overflows.is_empty(), "{:?}", b.overflows);
    }

    /// 本文を padding の溝まで広げる (modal の本文の形) のは数えない。
    /// 親の箱の外に出たら数える。`.border(..)` は見た目だけで箱を変えない。
    #[test]
    fn reaching_into_the_parents_padding_is_fine_but_not_past_its_edge() {
        let card = |w: f32| {
            div().w(Px(400.0)).h(Px(300.0)).child(
                div()
                    .w(Px(200.0))
                    .h(Px(100.0))
                    .p_px(16.0)
                    .border(2.0, crate::Color::WHITE)
                    .child(div().id("body").w(Px(w)).h(Px(20.0)).shrink(0.0)),
            )
        };
        // padding 16 から始まる。幅 184 なら右端 200 = 親の右端。
        assert!(build_tree(&card(184.0), 400.0, 300.0).overflows.is_empty());
        let b = build_tree(&card(190.0), 400.0, 300.0);
        assert_eq!(b.overflows.len(), 1, "{:?}", b.overflows);
        assert_eq!(b.overflows[0].by.right, 6.0);
    }

    /// 文字は、中身の先頭で見分けられるようにする。
    #[test]
    fn a_text_segment_shows_the_start_of_its_content() {
        let root = div().w(Px(100.0)).h(Px(40.0)).flex_row().child(
            text("サーバーに接続できません。ネットワークの設定を確認してください").shrink(0.0),
        );
        let b = build_tree(&root, 400.0, 300.0);
        assert_eq!(b.overflows.len(), 1, "{:?}", b.overflows);
        assert_eq!(b.overflows[0].path, "div[0] > text[0](\"サーバーに接続できません…\")");
    }

    /// 見た目だけの移動は崩れではない: 滑り込む途中の引き出し、ホバーで
    /// 大きくなるボタン。
    #[test]
    fn visual_only_moves_are_not_overflow() {
        let root = div().w(Px(400.0)).h(Px(300.0)).flex_row().children([
            div().id("drawer").w(Px(280.0)).h(Px(300.0)).shrink(0.0).tx(-280.0),
            div().id("big").w(Px(120.0)).h(Px(300.0)).shrink(0.0).scaled(1.1),
        ]);
        let b = build_tree(&root, 400.0, 300.0);
        assert!(b.overflows.is_empty(), "{:?}", b.overflows);
    }

    /// 小さな四角に 1 字置いたアイコン: 文字の箱 (行の高さ) は上下に行間の半分ずつ
    /// 出るが、墨は収まっている。縦はそこまで数えない。横は数える。
    #[test]
    fn a_glyph_in_a_small_square_is_not_reported_for_its_leading() {
        let icon = |w: f32| {
            div().w(Px(100.0)).h(Px(100.0)).child(
                div().w(Px(w)).h(Px(14.0)).items_center().justify_center().child(
                    text("✓").font_size(14.0).shrink(0.0),
                ),
            )
        };
        // 字の箱は高さ 14 の四角より上下に出るが、行間の半分 (2.8px) 以内。
        // (測り手なしの概算は 1 字でも幅 24 なので、横は余裕を持たせる。)
        assert!(build_tree(&icon(30.0), 400.0, 300.0).overflows.is_empty());
        // 行間を越えて出たら数える (横に切れている)。
        let b = build_tree(&icon(4.0), 400.0, 300.0);
        assert_eq!(b.overflows.len(), 1, "{:?}", b.overflows);
        assert!(b.overflows[0].by.right > 0.0 && b.overflows[0].by.top == 0.0);
    }

    /// 丸めの誤差 (0.5px 以下) は数えない。
    #[test]
    fn sub_pixel_differences_are_ignored() {
        let root = div()
            .w(Px(100.0))
            .h(Px(40.0))
            .child(div().w(Px(100.4)).h(Px(40.0)).shrink(0.0));
        assert!(build_tree(&root, 400.0, 300.0).overflows.is_empty());
    }
}

/// 等幅の文字の格子 ([#102](https://github.com/Mutafika/sabitori/issues/102))。
#[cfg(test)]
mod cell_grid_tests {
    use super::*;
    use crate::cell_grid::{CellFlags, CellGrid, GridCell};
    use crate::element::{cell_grid, div};
    use std::sync::Arc;

    const FG: Color = Color::WHITE;
    const RED: Color = Color::new(1.0, 0.0, 0.0, 1.0);

    fn term() -> Arc<CellGrid> {
        let mut g = CellGrid::new(80, 24, FG);
        g.put_str(0, 0, "$ ls", FG, None, CellFlags::NONE);
        g.put_str(0, 1, "error", RED, Some(Color::BLACK), CellFlags::BOLD);
        g.put_str(10, 1, "x", FG, Some(Color::BLACK), CellFlags::UNDERLINE);
        Arc::new(g)
    }

    fn commands(b: &BuildResult) -> (Vec<&RectDraw>, Vec<&crate::render_list::CellGridDraw>) {
        let mut rects = Vec::new();
        let mut grids = Vec::new();
        for c in &b.render_list.commands {
            match c {
                RenderCommand::Rect(r) => rects.push(r),
                RenderCommand::CellGrid(g) => grids.push(g),
                _ => {}
            }
        }
        (rects, grids)
    }

    /// レイアウト上は箱 1 つ。大きさは `cols * cell_w` × `rows * cell_h`。
    #[test]
    fn the_grid_is_one_box_sized_by_its_cells() {
        let root = div().child(cell_grid(term(), 8.0, 17.0).id("term"));
        let b = build_tree(&root, 1000.0, 600.0);
        let (_, grids) = commands(&b);
        assert_eq!(grids.len(), 1, "字形は命令 1 つにまとまる");
        assert_eq!(grids[0].rect(), Rect::new(0.0, 0.0, 640.0, 408.0));
        assert!(b.render_list.commands.iter().all(|c| !matches!(c, RenderCommand::Text(_))));
    }

    /// 背景は行ごとに同じ色の続きを 1 つにまとめる。下線は字の色で。
    #[test]
    fn backgrounds_merge_per_row_and_underlines_are_drawn() {
        let b = build_tree(&cell_grid(term(), 8.0, 17.0), 1000.0, 600.0);
        let (rects, _) = commands(&b);
        let bg: Vec<_> = rects.iter().filter(|r| r.rect.size.height == 17.0).map(|r| r.rect).collect();
        // "error" (0..5) と "x" (10) — 間が空いているので 2 つ。
        assert_eq!(bg, vec![Rect::new(0.0, 17.0, 40.0, 17.0), Rect::new(80.0, 17.0, 8.0, 17.0)]);
        let underline: Vec<_> = rects.iter().filter(|r| r.rect.size.height < 17.0).collect();
        assert_eq!(underline.len(), 1);
        assert_eq!(underline[0].rect.origin.x, 80.0);
        assert_eq!(underline[0].fill_color, FG);
    }

    /// id があれば、行の字形を使い回すための鍵が付く。
    #[test]
    fn an_id_gives_the_draw_a_row_cache_key() {
        let with_id = build_tree(&cell_grid(term(), 8.0, 17.0).id("term"), 1000.0, 600.0);
        let without = build_tree(&cell_grid(term(), 8.0, 17.0), 1000.0, 600.0);
        assert!(commands(&with_id).1[0].cache_key.is_some());
        assert!(commands(&without).1[0].cache_key.is_none());
    }

    /// スクロールの中の長いログ: 背景は見えている行のぶんだけ出す。
    #[test]
    fn only_visible_rows_emit_backgrounds() {
        let mut g = CellGrid::new(4, 1000, FG);
        for r in 0..1000 {
            g.put_str(0, r, "ab", FG, Some(RED), CellFlags::NONE);
        }
        let root = div()
            .w(crate::element::Dimension::Px(100.0))
            .h(crate::element::Dimension::Px(100.0))
            .flex_col()
            .scroll_manual(0.0, 170.0)
            .child(cell_grid(Arc::new(g), 8.0, 17.0).shrink(0.0));
        let b = build_tree(&root, 100.0, 100.0);
        let (rects, grids) = commands(&b);
        // 流した 170 から 270 まで = 10 行目から 15 行目の途中まで。
        assert_eq!(grids[0].visible_rows(Some(Rect::new(0.0, 0.0, 100.0, 100.0))), 10..16);
        assert_eq!(rects.len(), 6, "見えている 6 行ぶんだけ");
    }

    /// 2 セル幅の字の右半分は、背景だけ描いて字形は描かない (描画側の約束)。
    #[test]
    fn a_wide_character_keeps_its_spacer_background() {
        let mut g = CellGrid::new(4, 1, FG);
        g.set(0, 0, GridCell { ch: '漢', fg: FG, bg: Some(RED), flags: CellFlags::WIDE });
        g.set(1, 0, GridCell { ch: ' ', fg: FG, bg: Some(RED), flags: CellFlags::WIDE_SPACER });
        let b = build_tree(&cell_grid(Arc::new(g), 8.0, 17.0), 100.0, 100.0);
        let (rects, _) = commands(&b);
        assert_eq!(rects[0].rect, Rect::new(0.0, 0.0, 16.0, 17.0));
    }
}

/// 字の下の地 ([`TextDraw::backdrop`]、#165)。字の縁の濃さを地に合わせて決めるので、
/// 描く側へ渡す。
#[cfg(test)]
mod backdrop_tests {
    use super::*;
    use crate::cell_grid::CellGrid;
    use crate::element::{button, cell_grid, div, text};
    use std::sync::Arc;

    fn backdrops(root: &Element) -> Vec<Option<Color>> {
        build_tree(root, 400.0, 300.0).render_list.texts().map(|t| t.backdrop).collect()
    }

    /// いちばん近い、背景を持つ祖先 (自分を含む) の色。背景の無い入れ物は素通し。
    #[test]
    fn text_sees_the_nearest_background() {
        let dark = Color::from_hex("#1e1e1e");
        let light = Color::from_hex("#ffffff");
        let root = div().bg(dark).flex_col().children([
            text("暗い地"),
            div().child(div().child(text("入れ物を挟んでも暗い地"))),
            div().bg(light).child(text("明るい地")),
            button("ボタンの地").bg(light),
        ]);
        assert_eq!(backdrops(&root), vec![Some(dark), Some(dark), Some(light), Some(light)]);
    }

    /// 半透明の背景 (不透明度で薄めた背景も) は、下の地と混ぜた色 (GPU と同じく光の量で)。
    #[test]
    fn a_translucent_background_mixes_with_the_ground_under_it() {
        let veil = Color::WHITE.with_alpha(0.5);
        let mixed = veil.over(Color::BLACK);
        assert_eq!(backdrops(&div().bg(Color::BLACK).child(div().bg(veil).child(text("x")))), vec![Some(mixed)]);
        let faded = div().bg(Color::BLACK).child(div().opacity(0.5).bg(Color::WHITE).child(text("x")));
        assert_eq!(backdrops(&faded), vec![Some(mixed)]);
    }

    /// 下の分からない半透明でも、半分より濃ければその色を地とみなす。透ける窓の端末
    /// (地の色を不透明度 0.62 で壁紙の上に敷く) の字は、暗い地の上として描く。
    #[test]
    fn a_mostly_opaque_background_over_nothing_is_the_ground() {
        let term = Color::from_hex("#1e1e1e");
        let window = div().bg(term.with_alpha(0.62)).child(text("透ける窓"));
        assert_eq!(backdrops(&window), vec![Some(term)]);
    }

    /// 分からない地は `None` (描く側が字の明るさから推す) — 背景が 1 つも無い、
    /// 下の分からない薄い半透明、場所で色の変わるグラデーションと画像。
    #[test]
    fn an_unknown_ground_is_none() {
        assert_eq!(backdrops(&div().child(text("地なし"))), vec![None]);
        let veil = div().bg(Color::WHITE.with_alpha(0.3)).child(text("下が分からない薄い半透明"));
        assert_eq!(backdrops(&veil), vec![None]);
        let gradient = div()
            .bg(Color::BLACK)
            .child(div().gradient(Color::BLACK, Color::WHITE, 90.0).child(text("グラデーション")));
        assert_eq!(backdrops(&gradient), vec![None]);
        let pixels = crate::element::ImageData::new([0u8, 0, 0, 255].repeat(4), 2, 2);
        let on_image = div().bg(Color::WHITE).child(crate::element::image("絵", pixels).child(text("絵の上")));
        assert_eq!(backdrops(&on_image), vec![None]);
    }

    /// 格子も同じ地を持つ (地の色を持つセルは、描く側がその色を使う)。
    #[test]
    fn a_cell_grid_carries_the_ground_too() {
        let dark = Color::from_hex("#1e1e1e");
        let grid = Arc::new(CellGrid::new(4, 1, Color::WHITE));
        let b = build_tree(&div().bg(dark).child(cell_grid(grid, 8.0, 17.0)), 100.0, 100.0);
        let draw = b.render_list.commands.iter().find_map(|c| match c {
            RenderCommand::CellGrid(g) => Some(g),
            _ => None,
        });
        assert_eq!(draw.unwrap().backdrop, Some(dark));
    }
}

/// 後ろをぼかす箱 ([`Element::backdrop_blur`])。
#[cfg(test)]
mod backdrop_blur_tests {
    use super::*;
    use crate::element::{div, BackdropBlur, Dimension::Px};

    #[test]
    fn a_blurred_box_reports_where_it_is_drawn() {
        let root = div().w(Px(400.0)).h(Px(300.0)).child(
            div()
                .pos(20.0, 30.0)
                .w(Px(100.0))
                .h(Px(50.0))
                .rounded_px(12.0)
                .backdrop_blur(BackdropBlur::Popover),
        );
        let b = build_tree(&root, 400.0, 300.0);
        assert_eq!(b.backdrops.len(), 1, "{:?}", b.backdrops);
        let r = &b.backdrops[0];
        assert_eq!(r.rect, Rect::new(20.0, 30.0, 100.0, 50.0));
        assert_eq!(r.corner_radii, Corners::all(12.0));
        assert_eq!(r.opacity, 1.0);
        assert_eq!(r.material, BackdropBlur::Popover);
        assert_eq!(r.clip, None);
    }

    /// 祖先の不透明度と拡大は、描く箱と同じく掛かる (ドックのフェードと
    /// ホバーの拡大でぼかしが箱からずれない)。
    #[test]
    fn ancestor_opacity_and_scale_carry_over() {
        let root = div().w(Px(400.0)).h(Px(300.0)).child(
            div().w(Px(200.0)).h(Px(100.0)).opacity(0.5).scaled(2.0).child(
                div().w(Px(200.0)).h(Px(100.0)).rounded_px(10.0).backdrop_blur(BackdropBlur::Hud),
            ),
        );
        let b = build_tree(&root, 400.0, 300.0);
        let r = &b.backdrops[0];
        assert_eq!(r.opacity, 0.5);
        assert_eq!(r.rect, Rect::new(-100.0, -50.0, 400.0, 200.0));
        assert_eq!(r.corner_radii, Corners::all(20.0));
    }

    #[test]
    fn a_box_inside_a_clip_carries_the_clip() {
        let root = div().w(Px(400.0)).h(Px(300.0)).child(
            div().w(Px(100.0)).h(Px(100.0)).overflow_hidden().child(
                div().w(Px(100.0)).h(Px(200.0)).backdrop_blur(BackdropBlur::Menu),
            ),
        );
        let b = build_tree(&root, 400.0, 300.0);
        assert_eq!(b.backdrops[0].clip, Some(Rect::new(0.0, 0.0, 100.0, 100.0)));
    }

    #[test]
    fn boxes_without_it_report_nothing() {
        let root = div().w(Px(400.0)).h(Px(300.0)).bg(crate::Color::WHITE).child(div().w(Px(10.0)).h(Px(10.0)));
        assert!(build_tree(&root, 400.0, 300.0).backdrops.is_empty());
    }
}
