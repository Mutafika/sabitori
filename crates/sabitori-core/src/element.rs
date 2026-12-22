//! Declarative UI element builders.
//!
//! Provides a builder-pattern API for constructing UI trees:
//!
//! ```ignore
//! div()
//!     .w(Px(200.0)).h_full()
//!     .bg(theme.surface)
//!     .rounded(Px(8.0))
//!     .p(Px(16.0)).gap(8.0)
//!     .flex_col()
//!     .children([
//!         text("Hello").font_size(24.0).color(theme.text_primary),
//!         button("Click").accent(theme.primary).click(ctx, "go", |app: &mut App| app.go()),
//!     ])
//! ```

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use crate::{Color, Corners, Point};

// ---------------------------------------------------------------------------
// Dimension (local to avoid circular dep with sabitori-style)
// ---------------------------------------------------------------------------

/// CSS-like dimension value for the element builder API.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[derive(Default)]
pub enum Dimension {
    #[default]
    Auto,
    Px(f32),
    Percent(f32),
}


/// Shorthand constructors.
impl Dimension {
    pub fn px(v: f32) -> Self {
        Self::Px(v)
    }

    pub fn pct(v: f32) -> Self {
        Self::Percent(v)
    }
}

/// Convenience: `200.0.px()` and `50.0.pct()`.
pub trait DimensionExt {
    fn px(self) -> Dimension;
    fn pct(self) -> Dimension;
}

impl DimensionExt for f32 {
    fn px(self) -> Dimension {
        Dimension::Px(self)
    }
    fn pct(self) -> Dimension {
        Dimension::Percent(self)
    }
}

impl DimensionExt for i32 {
    fn px(self) -> Dimension {
        Dimension::Px(self as f32)
    }
    fn pct(self) -> Dimension {
        Dimension::Percent(self as f32)
    }
}

// Allow `Px(200.0)` shorthand at call site.
pub use Dimension::Auto;
pub use Dimension::Percent;
pub use Dimension::Px;

// ---------------------------------------------------------------------------
// Enums for layout properties
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlexDirection {
    #[default]
    Row,
    Column,
    RowReverse,
    ColumnReverse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlexWrap {
    #[default]
    NoWrap,
    Wrap,
    WrapReverse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlignItems {
    #[default]
    Stretch,
    Start,
    End,
    Center,
    /// 文字のベースラインを揃える。 フォントサイズの違う文字を横に並べたとき、
    /// `Center` は箱の中心を合わせるので大きい方の文字が沈んで見える。
    Baseline,
}

/// 子 1 個だけが親の [`AlignItems`] から外れる (CSS `align-self`)。
///
/// 親の指定を全員に効かせたうえで 1 個だけ例外にしたい、 が CSS では日常だが
/// sabitori には無かったので、 その子を別の入れ物で包んで逃がすしかなかった。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlignSelf {
    /// 親の [`AlignItems`] に従う (既定)。
    #[default]
    Auto,
    Stretch,
    Start,
    End,
    Center,
    Baseline,
}

/// 交差軸方向に**行そのもの**をどう配るか (CSS `align-content`)。
///
/// [`FlexWrap::Wrap`] で複数行になったとき、 または grid の行に効く。 折り返しが
/// 起きない限り意味を持たない ([`AlignItems`] と紛らわしいのはここ — あちらは
/// 「1 行の中で子をどこに置くか」)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlignContent {
    #[default]
    Start,
    End,
    Center,
    Stretch,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

/// 折り返した行の揃え方 (CSS `text-align`)。
///
/// **要素の箱の中で行がどう並ぶか**であって、 箱そのものの位置ではない。
/// 1 行しかないテキストを画面の中央に置きたいなら、 これではなく親の
/// [`JustifyContent::Center`] を使う。 これが効くのは折り返しが起きた後の
/// 2 行目以降を含む「行の揃え」。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlign {
    /// 書字方向の先頭側 (既定)。 日本語 / 英語なら左。
    #[default]
    Start,
    Center,
    /// 書字方向の末尾側。 日本語 / 英語なら右。
    End,
    /// 両端揃え。 最終行は先頭側のまま (CSS と同じ)。
    Justify,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum JustifyContent {
    #[default]
    Start,
    End,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Overflow {
    #[default]
    Visible,
    Hidden,
    Scroll,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    #[default]
    Relative,
    Absolute,
}

/// この要素が子をどう並べるか。
///
/// CSS の `display` のうち、 並べ方の 2 つ。 `none` にあたるのは
/// [`Element::hidden`] (並べ方を覚えたまま隠せるように、 別に持つ)。
///
/// 状態で出し分けるなら、 要素を**出さない**方が中身の計算ごと消える:
///
/// ```ignore
/// if self.show_sidebar { children.push(sidebar) }
/// ```
///
/// 幅で出し分ける (`.at(..)`) ときは、 要素を返す関数の中から消せないので
/// `.hidden()` を使う。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Display {
    /// フレックスボックス。 既定。
    #[default]
    Flex,
    /// グリッド。 [`Element::grid_cols`] / [`Element::grid_rows`] で線を引く。
    Grid,
}

// ---------------------------------------------------------------------------
// Grid
// ---------------------------------------------------------------------------

/// トラックの下限 / 上限に置ける大きさ。 単体で使うことは少なく、 普通は
/// [`Track`] のコンストラクタ越しに指定する。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum TrackSize {
    /// 固定 px。
    Px(f32),
    /// グリッド全体に対する割合 (0–100)。
    Pct(f32),
    /// 余った空間の分配比 (CSS の `fr`)。 **上限側にしか置けない** —
    /// 下限に書いた場合は `Auto` として扱う (CSS と同じ制約)。
    Fr(f32),
    /// 中身に合わせる。
    #[default]
    Auto,
    /// 折り返せるだけ折り返したときの幅。
    MinContent,
    /// 一切折り返さないときの幅。
    MaxContent,
}

/// グリッドのトラック (列 1 本 / 行 1 本) の大きさ。
///
/// 中身は CSS の `minmax(min, max)` そのままで、 下限と上限の対。
/// `Track::px(200.0)` のような単一指定は「下限も上限も 200px」に展開される。
///
/// ```ignore
/// // サイドバー固定 + 本文が余りを取る
/// .grid_cols([Track::px(240.0), Track::fr(1.0)])
///
/// // 3 等分
/// .grid_cols(Track::repeat(3, Track::fr(1.0)))
///
/// // 最低 120px を保証しつつ余りを分ける (カードの並べ方の定番)
/// .grid_cols(Track::repeat(4, Track::minmax(Track::px(120.0), Track::fr(1.0))))
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub min: TrackSize,
    pub max: TrackSize,
}

impl Track {
    /// 固定 px。
    pub fn px(v: f32) -> Self {
        Self::both(TrackSize::Px(v))
    }

    /// グリッド全体に対する割合 (0–100)。
    pub fn pct(v: f32) -> Self {
        Self::both(TrackSize::Pct(v))
    }

    /// 余りを分け合う (CSS の `1fr` = `Track::fr(1.0)`)。
    ///
    /// 下限は `0` ではなく `Auto` — CSS の `fr` と同じで、 **中身より小さくは
    /// ならない**。 中身を無視して等分したいなら
    /// `Track::minmax(Track::px(0.0), Track::fr(1.0))`。
    pub fn fr(v: f32) -> Self {
        Self { min: TrackSize::Auto, max: TrackSize::Fr(v) }
    }

    /// 中身に合わせる。
    pub fn auto() -> Self {
        Self::both(TrackSize::Auto)
    }

    /// 折り返せるだけ折り返したときの幅。
    pub fn min_content() -> Self {
        Self::both(TrackSize::MinContent)
    }

    /// 一切折り返さないときの幅。
    pub fn max_content() -> Self {
        Self::both(TrackSize::MaxContent)
    }

    /// `minmax(min, max)`。 `min` からは下限が、 `max` からは上限が採られる。
    pub fn minmax(min: Track, max: Track) -> Self {
        Self { min: min.min, max: max.max }
    }

    /// 同じトラックを `n` 本。 CSS の `repeat(n, ..)` に当たるが、 本数は
    /// 呼び出し側が決める (`auto-fill` / `auto-fit` は未対応)。
    pub fn repeat(n: usize, track: Track) -> Vec<Track> {
        vec![track; n]
    }

    fn both(s: TrackSize) -> Self {
        Self { min: s, max: s }
    }
}

/// グリッド内での位置。 [`Element::col`] / [`Element::row`] に渡す。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridPlacement {
    /// 自動配置 (既定)。
    #[default]
    Auto,
    /// 指定した**線**に接する。 1 始まりで、 負の値は末尾から数える
    /// (`-1` = 最後の線)。 CSS の `grid-column-start` と同じ数え方。
    Line(i16),
    /// トラックを `n` 本ぶんまたぐ。
    Span(u16),
}

/// 自動配置の進み方 (CSS `grid-auto-flow`)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridAutoFlow {
    /// 行を左から埋めて、 足りなくなったら行を足す (既定)。
    #[default]
    Row,
    /// 列を上から埋めて、 足りなくなったら列を足す。
    Column,
    /// `Row` + 隙間詰め。 後ろの小さい要素が前の穴に入る。
    RowDense,
    /// `Column` + 隙間詰め。
    ColumnDense,
}

// ---------------------------------------------------------------------------
// Edge dimensions (padding / margin)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EdgeDimensions {
    pub top: Dimension,
    pub right: Dimension,
    pub bottom: Dimension,
    pub left: Dimension,
}

impl EdgeDimensions {
    pub fn all(v: Dimension) -> Self {
        Self { top: v, right: v, bottom: v, left: v }
    }

    pub fn axes(vertical: Dimension, horizontal: Dimension) -> Self {
        Self { top: vertical, right: horizontal, bottom: vertical, left: horizontal }
    }
}

// ---------------------------------------------------------------------------
// Box shadow
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoxShadow {
    pub color: Color,
    pub offset: Point,
    pub blur: f32,
    pub spread: f32,
}

impl Default for BoxShadow {
    fn default() -> Self {
        Self {
            color: Color::TRANSPARENT,
            offset: Point::ZERO,
            blur: 0.0,
            spread: 0.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Image types
// ---------------------------------------------------------------------------

/// Raw decoded image data. Uses Arc for cheap cloning in view() calls.
#[derive(Clone, Debug)]
pub struct ImageData {
    pub rgba: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
}

impl ImageData {
    pub fn new(rgba: Vec<u8>, width: u32, height: u32) -> Self {
        Self { rgba: Arc::new(rgba), width, height }
    }
}

/// How an image fills its container.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjectFit {
    /// Scale to fill, cropping if necessary. Preserves aspect ratio.
    #[default]
    Cover,
    /// Scale to fit entirely within the box. Preserves aspect ratio.
    Contain,
    /// Stretch to fill (ignores aspect ratio).
    Fill,
}

// ---------------------------------------------------------------------------
// ElementStyle — resolved style for a single element
// ---------------------------------------------------------------------------

/// Per-range background highlight for a text element — Word-style "find in
/// page" highlight. `ranges` are `(byte_start, byte_end)` offsets into the
/// text's content; the runtime paints a background rect behind the glyphs of
/// each range, drawn below the text and above the element background. It reuses
/// the same glyph-hitbox layout the text selection system uses, so highlights
/// track wrapping and CJK shaping exactly. `current` (an index into `ranges`)
/// is painted in `current_color` instead of `color` — used to accent the
/// active match in a find bar. Set via `Element::highlight`.
#[derive(Clone, Debug)]
pub struct HighlightSpec {
    /// Byte ranges `(start, end)` into the text content to highlight.
    pub ranges: Vec<(usize, usize)>,
    /// Background color for every range except `current`.
    pub color: Color,
    /// Index into `ranges` of the active match, or `None`.
    pub current: Option<usize>,
    /// Background color for the `current` match.
    pub current_color: Color,
}

impl Default for HighlightSpec {
    fn default() -> Self {
        Self {
            ranges: Vec::new(),
            color: Color::TRANSPARENT,
            current: None,
            current_color: Color::TRANSPARENT,
        }
    }
}

/// One clickable + hoverable byte range inside a text element's content.
/// Resolved to on-screen rects through the same glyph-hitbox layout the text
/// selection / [`HighlightSpec`] systems use, so it tracks wrapping and CJK
/// shaping exactly. A pointer press inside the range dispatches
/// `DeclarativeApp::on_click(id)`; `tooltip` (if set) shows on hover; the range
/// is underlined in `color`. Set via `Element::link_ranges` — used for in-body
/// 条文リンク (citation links) in flowing text.
#[derive(Clone, Debug)]
pub struct LinkRange {
    /// Byte offset range `[start, end)` into the (untruncated) text content.
    pub start: usize,
    pub end: usize,
    /// Dispatched via `DeclarativeApp::on_click` when the range is clicked.
    pub id: String,
    /// Hover-preview text (shown through the tooltip system). `None` = no tooltip.
    pub tooltip: Option<String>,
    /// Underline color for the range.
    pub color: Color,
}

/// 押すと窓そのものに起きること ([`Element::window_action`])。タイトルバーを自前で
/// 描く窓 (`Titlebar::Custom`・`decorations()` が `false`) の、最小化・拡大・閉じる
/// ボタン用。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowAction {
    /// しまう (Dock・タスクバーへ)。
    Minimize,
    /// 拡大と元の大きさを行き来する。
    ToggleMaximize,
    /// フルスクリーンに入る / 抜ける。
    ToggleFullscreen,
    /// 閉じる。OS の閉じるボタンと同じ道を通る — アプリの `Drop` も走り、
    /// 最後の窓ならアプリが終わる。
    Close,
}

/// 支援技術に伝える、 この要素の役割。
///
/// GPU で全部自前描画している以上、 OS から見ると窓の中身はただのピクセルで、
/// VoiceOver / NVDA / Narrator からは**完全に空の窓**に見える (issue #21)。
/// ネイティブウィジェットを使うツールキットと違い、 「何もしなければそこそこ動く」
/// という逃げ道が無い。 役割とラベルを構造として書けるようにするのが第一歩。
///
/// 値は ARIA / accesskit の role にほぼ対応する。 迷ったら [`Role::Group`]
/// (意味を持たない入れ物) にしておくこと — 嘘の役割は無いより悪い。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Role {
    /// 意味を持たない入れ物。 レイアウトのためだけの `div` はこれ。
    #[default]
    Group,
    /// 押すと何かが起きるもの。
    Button,
    /// 別の場所へ移動するもの。
    Link,
    /// 単一行のテキスト入力。
    TextInput,
    /// 複数行のテキスト入力。
    TextArea,
    /// 伏字のテキスト入力 (パスワード欄)。支援技術には「中身を読み上げては
    /// いけない欄」として伝わる (ARIA の `textbox` + `aria-hidden` 相当ではなく、
    /// accesskit の `PasswordInput`)。
    Password,
    /// on/off の切り替え。
    Checkbox,
    /// 排他選択の 1 つ。
    Radio,
    /// 値を連続的に変えるつまみ。
    Slider,
    /// 選択肢を開くもの。
    ComboBox,
    /// 見出し。 階層は [`Element::heading_level`] で示す。
    Heading,
    /// 読み上げ対象の本文テキスト。
    Text,
    /// 画像。 内容は [`Element::label`] で説明する (alt テキスト相当)。
    Image,
    /// 一覧の入れ物。
    List,
    /// 一覧の 1 項目。
    ListItem,
    /// タブの並び。
    TabList,
    /// タブ 1 枚。
    Tab,
    /// モーダルなどの前面領域。
    Dialog,
    /// 進捗表示。
    ProgressBar,
    /// 区切り線。
    Separator,
    /// 行と列を持つ表。 中身は [`Role::Row`] → [`Role::Cell`] の入れ子。
    Table,
    /// 表の 1 行。
    Row,
    /// 表のセル。
    Cell,
    /// 表の列見出しセル。
    ColumnHeader,
    /// 入れ子の木構造の入れ物。
    Tree,
    /// 木の 1 項目。 深さは [`Element::heading_level`] に入れる (1 が根)。
    TreeItem,
}

/// スクロール位置を誰が持つか。 `overflow` が [`Overflow::Scroll`] のときだけ意味がある。
///
/// sabitori のスクロールには最初から 2 つのモデルがあったが、 データ上は区別が無く、
/// ランタイムは `Overflow::Scroll` の要素を**全部**管理対象にしていた。 そのため
/// アプリが自分で持っているつもりのオフセットが毎フレーム上書きされ、
/// **手動モードが事実上存在しなかった** (issue #14)。 その区別をここで明示する。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollOwner {
    /// ランタイムが位置を持つ。 要素の `id` がその状態のキーで、 ホイール・慣性・
    /// バウンスはランタイムが面倒を見る。 [`Element::scroll`] が設定する。
    ///
    /// **`id` が無い要素は管理対象にならない** (キーが無いので状態を引けない)。
    /// `.scroll(id)` は id を必ず取るので、 その道を通れば起こらない。
    #[default]
    Runtime,
    /// アプリが位置を持つ。 ランタイムは `scroll_x` / `scroll_y` に触れないので、
    /// ホイールは `on_scroll_xy` などで自分で受けて値を進める。
    /// [`Element::scroll_manual`] が設定する。
    App,
}

/// 1 字の動き ([`Element::glyph_motion`])。字の箱の真ん中を中心に回し・拡げ、
/// そのあとずらす。既定 (`Default`) は動かない。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphMotion {
    /// ずらす量 (論理 px)。
    pub dx: f32,
    pub dy: f32,
    /// 回す角 (ラジアン、画面上で時計回り)。
    pub rotation: f32,
    /// 大きさの倍率。
    pub scale: f32,
    /// 不透明度 (文字の色に掛ける)。
    pub opacity: f32,
}

impl Default for GlyphMotion {
    fn default() -> Self {
        Self { dx: 0.0, dy: 0.0, rotation: 0.0, scale: 1.0, opacity: 1.0 }
    }
}

/// 中身ごと描いた絵の重ね方 ([`Element::blend`])。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlendMode {
    /// ふつうに上に重ねる。
    #[default]
    Normal,
    /// 足す。重なるほど明るくなる (光・炎・粒子)。
    Add,
    /// スクリーン。明るくなるが白で飽和しにくい。
    Screen,
    /// 掛ける。暗くなる (影・紙の質感)。白は何も変えない。
    Multiply,
}

/// Backdrop-blur material for translucent panel windows. macOS-specific in
/// effect — on other platforms the trait method returning `Some(_)` is a
/// no-op. Variants mirror the AppKit `NSVisualEffectMaterial` enum.
///
/// 窓全体 (sabitori の `DeclarativeApp::backdrop_blur`) にも、要素 1 つの箱
/// ([`Element::backdrop_blur`]) にも使う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackdropBlur {
    Hud,
    Menu,
    Sidebar,
    UnderWindow,
    HeaderView,
    Popover,
    Titlebar,
}

/// Shape of a box's gradient fill (`background` → `gradient_end`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum GradientKind {
    /// No gradient — unless `gradient_angle` is non-zero (the older way of
    /// asking for a linear one, kept for trees that set the fields directly).
    #[default]
    None,
    /// Along `gradient_angle`. Unlike `None`, an angle of `0` (left → right)
    /// is a gradient too.
    Linear,
    /// Out from (`cx`, `cy`) — fractions of the box — to its farthest corner.
    Radial { cx: f32, cy: f32 },
}

/// Film grain over a box's fill. See [`Element::grain`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grain {
    /// How far a pixel may be pushed (perceived brightness, full swing).
    /// `0` = off.
    pub amount: f32,
    /// Picks the pattern.
    pub seed: u32,
}

impl Grain {
    pub const NONE: Grain = Grain { amount: 0.0, seed: 0 };
}

/// Complete resolved style for one element.
#[derive(Clone, Debug)]
pub struct ElementStyle {
    // Layout
    pub position: Position,
    /// フレックスか grid か。 [`Display::Flex`] が既定。
    pub display: Display,
    pub flex_direction: FlexDirection,
    pub flex_wrap: FlexWrap,
    pub align_items: AlignItems,
    pub justify_content: JustifyContent,
    /// この子だけ親の `align_items` から外れる。 [`AlignSelf::Auto`] (既定) は
    /// 「親に従う」。
    pub align_self: AlignSelf,
    /// grid で、 セルの中の主軸方向の寄せ。 flex では無視される。
    pub justify_self: AlignSelf,
    /// 折り返した**行**そのものの配り方。 折り返しか grid でだけ意味がある。
    /// `None` (既定) は taffy の既定に任せる。
    pub align_content: Option<AlignContent>,
    /// grid で、 セルの中の主軸方向の寄せの既定値 (子の `justify_self` が優先)。
    pub justify_items: Option<AlignItems>,
    /// 幅 ÷ 高さ。 片方の辺だけ決めれば、 もう片方がこの比で決まる。
    /// `None` (既定) = 比の拘束なし。
    pub aspect_ratio: Option<f32>,
    /// grid の列。 空 (既定) なら列は自動生成される。
    pub grid_template_columns: Vec<Track>,
    /// grid の行。 空 (既定) なら行は自動生成される。
    pub grid_template_rows: Vec<Track>,
    /// 自動配置の進み方。
    pub grid_auto_flow: GridAutoFlow,
    /// この要素が置かれる列 (開始, 終了)。
    pub grid_column: (GridPlacement, GridPlacement),
    /// この要素が置かれる行 (開始, 終了)。
    pub grid_row: (GridPlacement, GridPlacement),
    /// 兄弟の中での重なり順。 大きいほど手前。 既定は `0`。
    ///
    /// **同じ親を持つ兄弟の中でしか効かない** (CSS の重なり文脈と同じ)。
    /// 親を飛び越えて最前面に出したいなら [`Element::overlay`] を使うこと。
    pub z_index: i32,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    /// Flex base size along the parent's main axis. `Auto` (default) sizes
    /// from the width/height property, falling back to content size — the
    /// CSS `flex-basis: auto` behavior. `flex_1()` sets this to `Px(0.0)`
    /// (Tailwind `flex-1` = `flex: 1 1 0%`) so growing items split the
    /// *free* space instead of starting from their content size.
    pub flex_basis: Dimension,
    pub gap: f32,
    pub width: Dimension,
    pub height: Dimension,
    pub min_width: Dimension,
    pub min_height: Dimension,
    pub max_width: Dimension,
    pub max_height: Dimension,
    pub padding: EdgeDimensions,
    pub margin: EdgeDimensions,
    pub overflow: Overflow,
    /// Inset for absolute positioning (top, right, bottom, left).
    pub inset_top: Dimension,
    pub inset_right: Dimension,
    pub inset_bottom: Dimension,
    pub inset_left: Dimension,
    /// Scroll offset in logical pixels (x, y). Applied when overflow is Scroll.
    pub scroll_x: f32,
    pub scroll_y: f32,
    /// スクロール位置を誰が持つか。 [`Overflow::Scroll`] のときだけ意味がある。
    pub scroll_owner: ScrollOwner,

    // Visual
    pub background: Color,
    /// Gradient end color. `background` is the start.
    pub gradient_end: Color,
    /// Gradient angle in radians (0 = left-to-right, PI/2 = top-to-bottom).
    /// Only read for [`GradientKind::Linear`] — and, for trees that set the
    /// fields by hand, when `gradient_kind` is `None` and this is non-zero.
    pub gradient_angle: f32,
    /// Shape of the gradient from `background` to `gradient_end`.
    pub gradient_kind: GradientKind,
    /// Film grain over the fill. See [`Grain`].
    pub grain: Grain,
    pub corner_radius: Corners<f32>,
    pub border_color: Color,
    pub border_width: f32,
    pub shadow: Option<BoxShadow>,
    pub opacity: f32,
    pub object_fit: ObjectFit,
    /// 回転角 (ラジアン)。正 = 画面上時計回り (Y 下向き座標系)。
    ///
    /// 矩形は**中心**まわり (線描画 = 回転した細 rect 用)、テキストは
    /// **原点** (レイアウト後の左上) まわりに回る。CAD の注記が挿入点まわりに
    /// 回る仕様に合わせたため。背景付きの要素を回すと箱とラベルはずれる。
    pub rotation: f32,
    /// 要素を**子孫ごと**回す角 (ラジアン、画面上で時計回り)。中心まわり。
    /// [`Element::rotate`] を参照。`rotation` (その要素の箱か文字だけを回す) とは別。
    pub rotate: f32,
    /// 要素を中身ごとぼかす幅 (標準偏差、論理 px)。[`Element::blur`] を参照。
    pub blur: f32,
    /// 中身ごと描いた絵を、下にどう重ねるか。[`Element::blend`] を参照。
    pub blend: BlendMode,
    /// 中身ごと描いた絵を拡大縮小する倍率 ([`Element::zoom`])。1 = そのまま。
    pub zoom: f32,
    /// 箱の後ろ (窓の後ろにある物) をぼかす素材 ([`Element::backdrop_blur`])。
    pub backdrop_blur: Option<BackdropBlur>,
    /// 文字の 1 字ずつの動き ([`Element::glyph_motion`])。字の番号 (`chars()` の順) で引く。
    pub glyph_motion: Option<std::sync::Arc<[GlyphMotion]>>,
    /// 縦書き ([`Element::vertical`])。
    pub vertical: bool,
    /// Visual-only X offset, applied after layout. Does not push siblings —
    /// taffy still measures the element at its laid-out slot, but the rect
    /// (and its hit region) is rendered shifted by this many px. Drives
    /// hover-spring "lift / pull" effects without disturbing flex flow.
    pub translate_x: f32,
    /// Visual-only Y offset. See `translate_x` for semantics.
    pub translate_y: f32,
    /// Visual-only uniform scale about the element's **center**, applied after
    /// layout and inherited by the whole subtree — the CSS `transform: scale()`
    /// model. `1.0` (default) = no scaling.
    ///
    /// Nothing is re-laid-out: taffy still measures the element at its natural
    /// size and siblings stay put, so a button that scales to 0.95 on press
    /// doesn't shove the row around. Everything drawn inside scales with it —
    /// rect geometry, corner radii, border and shadow widths, font sizes,
    /// polyline points — and so does the hit region, which keeps the pointer
    /// and the pixels in agreement.
    ///
    /// This is what `.hover(|s| s.scale(1.1))` / `.active(|s| s.scale(0.95))`
    /// fold into.
    pub scale: f32,

    // Text (inherited)
    /// 文字の色。[`Element::color`] を書かなければ、ランタイムがテーマと下の地から決める
    /// ([`resolve_text_colors`])。テーマを持たない描き方 (`offscreen`、`sabitori-reel`、
    /// [`build_tree`](crate::build::build_tree) を直に呼ぶ) では、既定の白のまま。
    pub color: Color,
    /// [`Element::color`] で色を指定したか。
    pub color_set: bool,
    pub font_size: f32,
    pub bold: bool,
    /// 斜体。 フォントが斜体の face を持たない場合は cosmic-text が傾けて代用する。
    pub italic: bool,
    pub monospace: bool,
    /// 折り返した行の揃え方。 折り返しが起きない 1 行のテキストでは効かない
    /// (要素の箱が中身ぴったりなので、 揃える余白が無い)。
    pub text_align: TextAlign,
    /// Specific font family for this element's text, overriding the generic
    /// (and any app-level preferred) family at shaping time. `None` (default)
    /// keeps the normal resolution: monospace/sans-serif generics, optionally
    /// redirected by the renderer's preferred families. Set it to render text
    /// in a *named* face regardless of app defaults — e.g. a font picker
    /// previewing each row in its own font (Word-style).
    pub font_family: Option<String>,
    /// Explicit font weight (100–900) overriding `bold`. `None` (default)
    /// derives from `bold` (700 when bold, else 400). Set via `.font_weight(n)`.
    pub font_weight: Option<u16>,
    /// Extra inter-glyph tracking in logical px (`.letter_spacing(px)`).
    /// `0.0` (default) = the font's natural advances. Negative tightens.
    pub letter_spacing: f32,
    /// Line height as a multiple of `font_size` (`.line_height(mult)`).
    /// `None` (default) = 1.4, the framework-wide default.
    pub line_height: Option<f32>,
    /// Maximum visible line count for wrapped text. `None` (default)
    /// means unlimited — wrap to as many lines as the content needs
    /// (Excel-cell style). `Some(n)` clips to `n` lines and appends
    /// `…` at the end of line `n` if more content follows. Combined
    /// with the container's `max_width` (or its computed width when
    /// inside a sized parent), this gives CSS `line-clamp` semantics
    /// for declarative apps.
    pub max_lines: Option<u32>,
    /// Framework-drawn scrollbar thumb color for `Overflow::Scroll`
    /// containers (`.scrollbar(color)`). `None` (default) draws nothing.
    /// When set, a thin rounded thumb is drawn at the container's right
    /// edge whenever the content overflows vertically — position/size from
    /// the same animated scroll offset the content renders with. Indicator
    /// only: it adds no hit region, so click/wheel routing is untouched.
    pub scrollbar_thumb: Option<Color>,
    /// 帯を**掴める**ようにする（`.scrollbar_grab(幅)`）。`None`（既定）は
    /// 印だけで、今までどおり当たり領域を持たない。
    ///
    /// 値は掴める幅（右端から内側へ px）。描かれる帯は 4px だが、そこを狙わせると
    /// 掴み損ねて下の中身が選ばれるので、既定は
    /// [`crate::scrollbar::DEFAULT_LANE`]。掴みはランタイムが受けるので、
    /// アプリは位置も押しも持たなくていい。
    pub scrollbar_grab: Option<f32>,
    /// 指が帯に乗っている間の色。`None` なら変わらない。
    pub scrollbar_hover: Option<Color>,
    /// 掴んでいる間の色。`None` なら変わらない。
    pub scrollbar_held: Option<Color>,
    /// Per-range background highlights for this element's text. Empty
    /// (default) draws nothing. Only text/button draws read it. Set via
    /// `.highlight(HighlightSpec { .. })`, which appends — see there for why
    /// this is a list rather than a single spec.
    pub highlight: Vec<HighlightSpec>,
    /// Clickable/hoverable byte ranges in a text element (in-body links).
    /// `.link_ranges(..)`.
    pub link_ranges: Option<Vec<LinkRange>>,
    /// 文字ごとの前景色 ([`Element::color_spans`])。`None` = 単色。
    ///
    /// `Arc` なのは、毎フレーム複製しないため (#80 と同じ理由)。
    pub color_spans: Option<std::sync::Arc<[ColorSpan]>>,
    /// 横スクロールしても置いていかれない ([`Element::sticky_x`])。
    pub sticky_x: bool,
    /// 縦スクロールしても置いていかれない ([`Element::sticky_y`])。
    pub sticky_y: bool,
    /// 親からはみ出していても知らせない ([`Element::allow_overflow`])。
    pub allow_overflow: bool,
    /// 隠す (`display: none`)。[`Element::hidden`]。
    pub hidden: bool,
    /// **別の要素の箱に貼り付けて浮かせる指定** ([`Element::anchor_to`])。
    ///
    /// レイアウトが終わってから相手の箱を見て位置を決めるので、`view()` の中で
    /// 座標を知らなくてよい。`Box` なのは、ほとんどの要素で `None` のまま
    /// `ElementStyle` を太らせないため。
    pub anchor: Option<Box<Anchor>>,
}

/// **本文のバイト範囲に別の前景色を塗る指定** ([`Element::color_spans`])。
///
/// 文字ごとに色が変わる格子 (端末・表・コード・差分) を、**1 行 1 要素**で
/// 書くためのもの。これが無かったころは 1 文字 1 要素にするしかなく、
/// 80×24 の端末で 1920 要素/フレームになっていた
/// ([#78](https://github.com/Mutafika/sabitori/issues/78))。
///
/// 範囲は `text()` に渡した文字列のバイト位置。折り返しても切り詰められても
/// 意味は変わらない (範囲外になった分は塗られないだけ)。重なったときは
/// **先に書いたほうが勝つ** (`HighlightSpec` と同じ)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorSpan {
    pub start: usize,
    pub end: usize,
    pub color: Color,
}

impl From<(std::ops::Range<usize>, Color)> for ColorSpan {
    fn from((range, color): (std::ops::Range<usize>, Color)) -> Self {
        Self { start: range.start, end: range.end, color }
    }
}

impl From<&(std::ops::Range<usize>, Color)> for ColorSpan {
    fn from((range, color): &(std::ops::Range<usize>, Color)) -> Self {
        Self { start: range.start, end: range.end, color: *color }
    }
}

impl From<&ColorSpan> for ColorSpan {
    fn from(s: &ColorSpan) -> Self {
        *s
    }
}

/// 浮かせる要素を**別の要素の箱に貼り付ける**指定 ([`Element::anchor_to`])。
///
/// ドロップダウンのメニュー・ポップオーバー・吹き出しのように「あの要素の
/// すぐ下に出したい」ものは、相手の画面上の位置を知らないと置けない。これまでは
/// 1 フレーム前のビルド結果から矩形を拾って (`BuildResult::region_rect`) アプリが
/// 覚えておく必要があり、**開いた最初のフレームだけ位置がずれた**
/// ([#75](https://github.com/Mutafika/sabitori/issues/75) の 4)。
///
/// この指定はレイアウトの**後**に解決されるので、同じフレームで正しい位置に出る。
/// 画面からはみ出す側に開こうとしたときは反対側へ折り返す。
#[derive(Clone, Debug)]
pub struct Anchor {
    /// 貼り付ける相手の要素 id。見つからなければ**何もしない**
    /// (要素は自分の `pos()` のまま出る)。
    pub to: String,
    /// 相手のどちら側に出すか。収まらなければ反対側へ折り返す。
    pub placement: Placement,
    /// 相手との隙間 (px)。
    pub gap: f32,
    /// 相手と同じ幅にする。ドロップダウンのメニューはこれが要る。
    pub match_width: bool,
}

/// [`Anchor`] で、相手のどちら側に出すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// 下に出す (ドロップダウン)。収まらなければ上。
    Below,
    /// 上に出す。収まらなければ下。
    Above,
    /// 右に出す (サブメニュー)。収まらなければ左。
    Right,
    /// 左に出す。収まらなければ右。
    Left,
}

impl Default for ElementStyle {
    fn default() -> Self {
        Self {
            position: Position::Relative,
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::NoWrap,
            align_items: AlignItems::Stretch,
            justify_content: JustifyContent::Start,
            align_self: AlignSelf::Auto,
            justify_self: AlignSelf::Auto,
            align_content: None,
            justify_items: None,
            aspect_ratio: None,
            grid_template_columns: Vec::new(),
            grid_template_rows: Vec::new(),
            grid_auto_flow: GridAutoFlow::Row,
            grid_column: (GridPlacement::Auto, GridPlacement::Auto),
            grid_row: (GridPlacement::Auto, GridPlacement::Auto),
            z_index: 0,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Dimension::Auto,
            gap: 0.0,
            width: Dimension::Auto,
            height: Dimension::Auto,
            min_width: Dimension::Auto,
            min_height: Dimension::Auto,
            max_width: Dimension::Auto,
            max_height: Dimension::Auto,
            padding: EdgeDimensions::default(),
            margin: EdgeDimensions::all(Dimension::Px(0.0)),
            overflow: Overflow::Visible,
            inset_top: Dimension::Auto,
            inset_right: Dimension::Auto,
            inset_bottom: Dimension::Auto,
            inset_left: Dimension::Auto,
            scroll_x: 0.0,
            scroll_y: 0.0,
            scroll_owner: ScrollOwner::Runtime,
            background: Color::TRANSPARENT,
            gradient_end: Color::TRANSPARENT,
            gradient_angle: 0.0,
            gradient_kind: GradientKind::None,
            grain: Grain::NONE,
            corner_radius: Corners::all(0.0),
            border_color: Color::TRANSPARENT,
            border_width: 0.0,
            shadow: None,
            opacity: 1.0,
            object_fit: ObjectFit::default(),
            rotation: 0.0,
            rotate: 0.0,
            blur: 0.0,
            blend: BlendMode::Normal,
            zoom: 1.0,
            backdrop_blur: None,
            glyph_motion: None,
            vertical: false,
            translate_x: 0.0,
            translate_y: 0.0,
            scale: 1.0,
            color: Color::WHITE,
            color_set: false,
            font_size: 14.0,
            bold: false,
            italic: false,
            monospace: false,
            text_align: TextAlign::Start,
            font_family: None,
            font_weight: None,
            letter_spacing: 0.0,
            line_height: None,
            max_lines: None,
            scrollbar_thumb: None,
            scrollbar_grab: None,
            scrollbar_hover: None,
            scrollbar_held: None,
            highlight: Vec::new(),
            link_ranges: None,
            color_spans: None,
            sticky_x: false,
            sticky_y: false,
            allow_overflow: false,
            hidden: false,
            anchor: None,
        }
    }
}

/// Extended typographic controls layered on top of `font_size` / `bold` /
/// `monospace`. Bundled into one value so the shaping path (measure + render)
/// threads a single param instead of three loose ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Typography {
    /// Explicit weight (100–900). `None` derives from `bold`
    /// (700 when bold, else 400).
    pub weight: Option<u16>,
    /// Extra tracking between glyphs, in logical px. `0.0` = natural advances.
    pub letter_spacing: f32,
    /// Line height as a multiple of the font size. `None` = 1.4.
    pub line_height: Option<f32>,
    /// 斜体。 face に斜体が無ければ合成斜体になる。
    pub italic: bool,
    /// 折り返した行の揃え方。 **幅が決まっている要素でのみ効く** — 揃える
    /// 相手の余白が無ければ何も起きない。
    pub align: TextAlign,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            weight: None,
            letter_spacing: 0.0,
            line_height: None,
            italic: false,
            align: TextAlign::Start,
        }
    }
}

impl Typography {
    /// Numeric weight to shape with, honoring `bold` when `weight` is unset.
    pub fn resolved_weight(&self, bold: bool) -> u16 {
        self.weight.unwrap_or(if bold { 700 } else { 400 })
    }

    /// Absolute line height in logical px for a given font size.
    pub fn line_height_px(&self, font_size: f32) -> f32 {
        font_size * self.line_height.unwrap_or(1.4)
    }
}

impl ElementStyle {
    /// Bundle this style's extended typographic controls for the shaper.
    pub fn typography(&self) -> Typography {
        Typography {
            weight: self.font_weight,
            letter_spacing: self.letter_spacing,
            line_height: self.line_height,
            italic: self.italic,
            align: self.text_align,
        }
    }
}

// ---------------------------------------------------------------------------
// Event callbacks
// ---------------------------------------------------------------------------

/// Boxed event callback. Use `Box<dyn FnMut()>` for click handlers etc.
pub type EventHandler = Box<dyn FnMut() + 'static>;

// ---------------------------------------------------------------------------
// Transition & interactive state styles
// ---------------------------------------------------------------------------

/// Which property to animate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransitionProperty {
    Background,
    BorderColor,
    Shadow,
    Opacity,
    Transform,
    All,
}

/// Animation type for transitions.
#[derive(Clone, Copy, Debug)]
pub enum TransitionKind {
    /// Duration-based easing.
    Easing { duration: f32, function: EasingFn },
    /// Physics-based spring.
    Spring { stiffness: f32, damping: f32 },
}

impl Default for TransitionKind {
    fn default() -> Self {
        Self::Spring {
            stiffness: 200.0,
            damping: 20.0,
        }
    }
}

/// CSS-style easing (subset, inlined to avoid cross-crate dep).
#[derive(Clone, Copy, Debug)]
pub enum EasingFn {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

/// A single transition declaration.
#[derive(Clone, Copy, Debug)]
pub struct Transition {
    pub property: TransitionProperty,
    pub kind: TransitionKind,
}

/// Style overrides for hover / active / focus states.
/// Only `Some` fields override the base style.
#[derive(Clone, Debug, Default)]
pub struct StateStyle {
    pub background: Option<Color>,
    pub border_color: Option<Color>,
    pub border_width: Option<f32>,
    pub shadow: Option<Option<BoxShadow>>,
    pub opacity: Option<f32>,
    pub corner_radius: Option<Corners<f32>>,
    /// Scale transform (1.0 = normal).
    pub scale: Option<f32>,
    /// X offset (for slide animations).
    pub translate_x: Option<f32>,
    /// Y offset (for slide animations).
    pub translate_y: Option<f32>,
    /// Gap override.
    pub gap: Option<f32>,
    /// Width override.
    pub width: Option<Dimension>,
    /// Height override.
    pub height: Option<Dimension>,
    /// Padding override (all sides).
    pub padding: Option<EdgeDimensions>,
    /// Text color override.
    pub color: Option<Color>,
    /// Font size override.
    pub font_size: Option<f32>,
    /// `background` を書いていなければ、テーマから塗りを決める。
    ///
    /// ランタイムが [`resolve_theme_tints`] で `AppTheme` と要素の地の色から
    /// 埋める。地が透明なら `hover_bg` / `select_bg`、色があればそれを
    /// `text_primary` の方へ少し寄せる (暗いテーマなら明るく、明るいテーマなら
    /// 暗くなる)。`button()` の hover / active はこれを立てて出荷している。
    pub theme_tint: bool,
}

impl StateStyle {
    /// Merge this state style onto a base ElementStyle, returning a new resolved style.
    ///
    /// フィールドの取りこぼしを防ぐため、畳み込み自体は [`fold_state_style`] に
    /// 一本化してある（かつて 3 箇所に同じ列挙があり、ここだけ `scale` /
    /// `translate_*` を落としていた）。
    pub fn apply_to(&self, base: &ElementStyle) -> ElementStyle {
        let mut s = base.clone();
        fold_state_style(&mut s, self, false);
        s
    }
}

// ---------------------------------------------------------------------------
// Element — the core tree node
// ---------------------------------------------------------------------------

/// A declarative UI element. Constructed via `div()`, `text()`, or `button()`.
pub struct Element {
    pub kind: ElementKind,
    /// スタイルは Box で持つ。ElementStyle は 536B あり、インラインだと Element が
    /// 1.2KB 超になって builder 式の入れ子 1 段ごとにそれがスタックへ積まれる —
    /// wasm32 の既定スタック 1MB を view() 構築だけで食い潰していた (#56)。
    /// 読み手は auto-deref でそのまま `el.style.x` と書ける。
    pub style: Box<ElementStyle>,
    pub children: Vec<Element>,
    /// Unique identifier for event dispatch (click/hover).
    pub id: Option<String>,
    pub on_click: Option<EventHandler>,
    pub on_hover: Option<EventHandler>,
    /// Whether this element can receive focus.
    pub focusable: bool,
    /// 支援技術に伝える役割。 `None` は「意味を持たない入れ物」(= [`Role::Group`])。
    /// [`Element::role`] で設定する。
    pub role: Option<Role>,
    /// 支援技術が読み上げる名前 (ARIA の `aria-label` 相当)。
    ///
    /// 中の文字がそのまま名前になる場合 (ボタンのラベル等) は不要。 アイコンだけの
    /// ボタンや画像のように、 **見た目からは名前が取れない**ものに付ける。
    /// [`Element::label`] で設定する。
    pub label: Option<String>,
    /// 見出しの階層 (1 が最上位)。 [`Role::Heading`] のときだけ意味がある。
    pub heading_level: Option<u8>,
    /// 無効状態。押しても鳴らず、フォーカスも当たらない (HTML の `disabled`)。
    /// [`Element::disabled`] で設定する。
    ///
    /// 押下そのものは**吸う** — 無効なボタンを押しても、下に居る親のクリックが
    /// 代わりに鳴ったりはしない (ブラウザと同じ)。右クリックは通る
    /// (コンテキストメニューは「操作」ではない)。
    pub disabled: bool,
    /// Style overrides while disabled. `button()` は既定で薄くなる。
    pub disabled_style: Option<Box<StateStyle>>,
    /// Style overrides when hovered. Box なのは style と同じ理由 (#56、220B×2)。
    pub hover_style: Option<Box<StateStyle>>,
    /// Style overrides when pressed/active.
    pub active_style: Option<Box<StateStyle>>,
    /// Transition declarations.
    pub transitions: Vec<Transition>,
    /// When true, this element (and all its children) renders on the overlay
    /// layer — drawn after all base-layer content so it appears on top.
    pub overlay: bool,
    /// 描く層 (0 が普通の層、大きいほど手前)。子孫は親の層を下回らない。
    /// 上掛け (`overlay`) はどの番号よりも手前。[`Element::layer`] を参照。
    pub layer: u8,
    /// Tooltip text shown on hover after a short delay.
    pub tooltip: Option<String>,
    /// Drag payload data. When set, this element can be dragged.
    pub drag_data: Option<String>,
    /// Whether this element is a drop zone (accepts dragged items).
    pub drop_zone: bool,
    /// Whether this element should animate in/out when added/removed from the tree.
    /// Requires `.id()` to be set for tracking.
    pub animate_presence: bool,
    /// Mouse cursor to display while hovering this element. `None` means
    /// "no opinion" — the runtime falls back to whatever the parent
    /// requests, or to the platform default if no ancestor opted in.
    /// Use `.cursor(Cursor::Pointer)` for clickable widgets that should
    /// show the hand cursor (buttons, links, tiles); leave it `None`
    /// for menu rows / panel bodies that should keep the default arrow
    /// per macOS HIG.
    pub cursor: Option<Cursor>,
    /// Opt this element (and its whole subtree) out of text selection —
    /// the CSS `user-select: none` equivalent. Text under a `no_select`
    /// ancestor never becomes a selection anchor/head, is never painted
    /// with the selection background, and is skipped by clipboard extract.
    ///
    /// Use it on chrome — toolbars, sidebars, table headers, status bars —
    /// so that dragging inside a panel doesn't smear a blue highlight over
    /// every label. Prose stays selectable because you simply don't set it
    /// there. Inherits down, so one call on the panel root covers it.
    ///
    /// Button labels are non-selectable regardless of this flag: a control
    /// label is not content.
    pub no_select: bool,
    /// 窓のつかみどころ ([`Element::window_drag`])。ここの空いた所を押すと、
    /// クリックの代わりに窓のドラッグ (ダブルクリックなら拡大) が始まる。
    pub window_drag: bool,
    /// 押すと窓そのものを操作する ([`Element::window_action`])。
    pub window_action: Option<WindowAction>,
    /// 右クリックを下へ通す ([`Element::right_click_through`])。コンテキストメニューの幕。
    pub right_click_through: bool,
    /// 窓の幅の区分ごとの上書き ([`Element::at`])。ランタイムが `view()` の直後に
    /// [`apply_size_rules`] で畳む。
    pub size_rules: Vec<SizeRule>,
    /// マスク ([`Element::mask`])。子とは別に、この要素の箱の大きさで組む。
    pub mask: Option<Box<Element>>,
}

/// 窓の幅の区分ごとの上書き 1 つ ([`Element::at`] / [`Element::at_least`] /
/// [`Element::at_most`])。
#[derive(Clone)]
pub struct SizeRule {
    /// 当てる区分の下限 (含む)。
    pub from: crate::SizeClass,
    /// 当てる区分の上限 (含む)。
    pub to: crate::SizeClass,
    /// 要素を受け取って上書きした要素を返す。ふつうの builder をそのまま書ける。
    pub apply: std::rc::Rc<dyn Fn(Element) -> Element>,
}

impl std::fmt::Debug for SizeRule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SizeRule({:?}..={:?})", self.from, self.to)
    }
}

/// 木ぜんたいの [`Element::at`] などを、窓の幅 `width` で畳む
/// ([#97](https://github.com/Mutafika/sabitori/issues/97))。
///
/// ランタイムは `view()` / `overlay_view()` / `view_for()` の直後に呼ぶので、
/// アプリが呼ぶ必要は無い。**木を `&Element` で受け取る口** — `build_tree`、
/// `testing::layout`、`offscreen::render` — は畳まない (`Element` は複製
/// できないので、借りたまま上書きを当てられない)。その前にこれを呼ぶこと。
///
/// 書いた順に当てる (後に書いた方が勝つ)。上書きの中で付けた `.at(..)` は
/// 当てない (畳み終わった木に規則が残らないように)。子は親の上書きの**後**に
/// 畳むので、上書きで差し替えた子の規則も効く。
pub fn apply_size_rules(element: &mut Element, width: f32) {
    let class = crate::SizeClass::from_width(width);
    fold_size_rules(element, class);
}

fn fold_size_rules(element: &mut Element, class: crate::SizeClass) {
    if !element.size_rules.is_empty() {
        let rules = std::mem::take(&mut element.size_rules);
        for rule in rules.iter().filter(|r| r.from <= class && class <= r.to) {
            let el = std::mem::replace(element, div());
            *element = (rule.apply)(el);
            element.size_rules.clear();
        }
    }
    for child in &mut element.children {
        fold_size_rules(child, class);
    }
}

/// Mouse-cursor preference for an [`Element`]. Mirrors the platform
/// values most apps actually need; runtime backends translate to their
/// native cursor type (winit `CursorIcon`, NSCursor, etc.). Add new
/// variants here as concrete needs arise rather than mirroring the full
/// matrix of every platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    /// Default arrow cursor.
    Default,
    /// Hand cursor for clickable elements (buttons, links).
    Pointer,
    /// I-beam cursor for text input regions.
    Text,
    /// Crosshair cursor for selection / picking.
    Crosshair,
    /// "Not allowed" cursor for disabled / forbidden actions.
    NotAllowed,
    /// Horizontal resize (`ew-resize`) cursor — drag-to-adjust affordance
    /// for numeric inputs and split panes.
    ResizeEw,
    /// Vertical resize (`ns-resize`) cursor — 上下に分割したペインの仕切り。
    ResizeNs,
    /// 左上 ↔ 右下の斜めの大きさ変え (`nwse-resize`) — 窓の左上・右下の角。
    ResizeNwse,
    /// 右上 ↔ 左下の斜めの大きさ変え (`nesw-resize`) — 窓の右上・左下の角。
    ResizeNesw,
}

#[derive(Clone, Debug)]
pub enum ElementKind {
    Div,
    Text { content: std::sync::Arc<str> },
    Button { label: std::sync::Arc<str>, accent: Option<Color> },
    Image { key: String, data: ImageData },
    /// Arc / ring segment — SDF-rasterized donut sector with separate
    /// active "fill" and inactive "track" colors. The element's layout
    /// rect defines the arc's bounding box; the arc fits inside the
    /// largest centered square. Use for tachometer gauges, activity
    /// rings, progress wheels.
    Arc(ArcKind),
    /// Polyline — an open sequence of connected segments, SDF-rasterized
    /// as capsules (see `line.wgsl`). Points are logical px relative to
    /// the element's layout box origin. Use for charts, sparklines,
    /// connectors.
    Polyline(PolylineKind),
    /// Goo — two rounded rects fused by an SDF smooth union, so they read
    /// as one blob with a liquid "neck" between them while close (see
    /// `goo.wgsl`). Shapes are logical px relative to the element's
    /// layout-box origin, like [`ElementKind::Polyline`]; the box itself
    /// draws nothing. Purely decorative — no layout or hit-test
    /// contribution from the shapes.
    /// Boxed: with its surface options a `GooKind` would grow every
    /// `Element` past the wasm stack budget (see `tests/size_probe.rs`).
    Goo(Box<GooKind>),
    /// 等幅の文字の格子 ([`cell_grid`])。レイアウト上は箱 1 つ。
    CellGrid(CellGridKind),
    /// 自由な形のパス ([`path`])。直線・ベジェ・円弧の輪郭を塗り、線を引く。座標は
    /// 要素の箱の左上からの論理 px (`view_box` があればその座標系)。
    Path(Box<crate::path::PathKind>),
}

/// 自由な形のパスを作る。直線・2 次 / 3 次ベジェ・円弧 (SVG の `d` で) の輪郭を、
/// `.fill(..)` で塗り、`.stroke(..)` で線を引く。`.trim(..)` で線を途中まで描けば
/// 「描かれていく」アニメになり、`.dash(..)` で点線になる。
///
/// 座標は要素の箱の左上からの論理 px。アイコンのように座標系の決まった形は
/// `.view_box(..)` を付けると箱いっぱいに引き伸ばす (縦横比は保つ)。箱は自分では
/// 大きさを持たないので、`.w(..)` / `.h(..)` で置き場所を決める (`polyline` と同じ)。
///
/// ```ignore
/// path().svg_path("M2 12 L9 19 L22 4").view_box(0.0, 0.0, 24.0, 24.0)
///     .w(Px(48.0)).h(Px(48.0))
///     .stroke(Color::WHITE, 3.0).trim(0.0, progress)
/// ```
pub fn path() -> Element {
    let mut e = div();
    e.kind = ElementKind::Path(Box::default());
    e
}

/// 読めない所の手前までを読む ([`Element::svg_path`])。
fn partial_svg(d: &str) -> Vec<crate::path::PathCmd> {
    // 後ろから縮めて、読める一番長い頭を探す (壊れたアイコン用の救済で、速さは要らない)。
    let mut end = d.len();
    while end > 0 {
        if let Ok(c) = crate::path::parse_svg(&d[..end]) {
            return c;
        }
        end -= 1;
        while end > 0 && !d.is_char_boundary(end) {
            end -= 1;
        }
    }
    Vec::new()
}

/// [`ElementKind::CellGrid`] の中身。
#[derive(Clone)]
pub struct CellGridKind {
    pub grid: std::sync::Arc<crate::cell_grid::CellGrid>,
    /// 1 セルの幅 (論理 px)。字形は `col * cell_w` に置く。
    pub cell_w: f32,
    /// 1 セルの高さ (論理 px)。字形は行の中で上下の中央に置く。
    pub cell_h: f32,
}

impl std::fmt::Debug for CellGridKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "CellGridKind({}x{}, cell {}x{})",
            self.grid.cols, self.grid.rows, self.cell_w, self.cell_h
        )
    }
}

/// Layout-relative polyline parameters. Wrapped inside
/// [`ElementKind::Polyline`]. Points are in logical px relative to the
/// element's layout-box origin, so a chart widget can size a box and
/// plot into its local `0..w × 0..h` space.
#[derive(Clone, Debug)]
pub struct PolylineKind {
    /// Vertices in logical px, relative to the element's layout box origin.
    ///
    /// [`normalized`](Self::normalized) が立っていると `0.0..=1.0` の割合として
    /// 読まれ、レイアウトが決まった箱の大きさに掛けられる。
    pub points: Vec<(f32, f32)>,
    /// Stroke width (logical px).
    pub width: f32,
    /// Stroke color.
    pub color: Color,
    /// 点を箱に対する割合 (`0.0..=1.0`) として読むか。
    ///
    /// **`view()` の中では要素の幅が分からない** — レイアウトはそのあとに
    /// 走るので、グラフを描くアプリは「窓の幅からサイドバーの幅を引く」
    /// といった計算を自分で書いていた。箱が決まってから掛けるほうが、
    /// リサイズにも勝手に追随する
    /// ([#75](https://github.com/Mutafika/sabitori/issues/75) の 11)。
    pub normalized: bool,
}

/// Two rounded rects drawn as one shape. Wrapped inside [`ElementKind::Goo`].
#[derive(Clone, Copy, Debug)]
pub struct GooKind {
    /// First shape, logical px relative to the element's layout-box origin.
    pub a: crate::Rect,
    /// Second shape, same space as `a`.
    pub b: crate::Rect,
    /// Corner radius of `a` (clamped to half its shorter side).
    pub radius_a: f32,
    /// Corner radius of `b` (clamped to half its shorter side).
    pub radius_b: f32,
    /// Smooth-union radius (logical px). The shapes fuse once the gap
    /// between their edges drops below `smooth / 2`, and overlapping
    /// shapes get a fillet of about that size; `0` = plain union.
    pub smooth: f32,
    /// Fill color (top of the body when `color_end` is set).
    pub color: Color,
    /// Fill color at the bottom of shape `b`: a top-to-bottom gradient
    /// over the body. `None` = flat `color`.
    pub color_end: Option<Color>,
    /// Rim just inside the fused edge: width (logical px) and color.
    pub border_width: f32,
    pub border_color: Color,
    /// Drop shadow of the fused shape (`spread` is ignored).
    pub shadow: Option<BoxShadow>,
}

/// Layout-independent arc parameters. Wrapped inside [`ElementKind::Arc`].
#[derive(Clone, Copy, Debug)]
pub struct ArcKind {
    /// Active fill fraction in `[0, 1]`. Pixels in the angular range
    /// `[start_angle, start_angle + value * sweep_angle]` use
    /// `fill_color`; the remainder uses `track_color`.
    pub value: f32,
    /// First angle of the full arc (radians, screen-space convention:
    /// y grows down, so `0.75π` is bottom-left, `1.5π` is straight up).
    pub start_angle: f32,
    /// Total angular sweep of the arc (radians).
    pub sweep_angle: f32,
    /// Donut band width (logical px). Inner radius is computed as
    /// `outer_radius - thickness` where `outer_radius` is half the
    /// element's smaller layout dimension.
    pub thickness: f32,
    /// Color of the active fill arc.
    pub fill_color: Color,
    /// Color of the inactive track arc.
    pub track_color: Color,
}

impl std::fmt::Debug for Element {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Element")
            .field("kind", &self.kind)
            .field("style", &self.style)
            .field("children", &self.children)
            .field("id", &self.id)
            .field("on_click", &self.on_click.as_ref().map(|_| ".."))
            .field("on_hover", &self.on_hover.as_ref().map(|_| ".."))
            .finish()
    }
}

// ---------------------------------------------------------------------------
// State style folding (hover / active)
// ---------------------------------------------------------------------------

/// Fold the hover and press state styles of a whole tree into its base styles.
///
/// Runs on the element tree *before* layout, so state overrides that change
/// geometry (`width` / `height` / `padding` / `gap`) work like any other style —
/// taffy simply measures the folded values.
///
/// Precedence is press over hover over base, matching
/// `sabitori_scene::NodeStyle::effective_style`. Both are folded when both
/// apply, so `.active()` only has to name what actually differs while pressed.
///
/// `animated` elements (those with `transitions`) are handled by
/// `StyleAnimator` for the fields it interpolates; see [`fold_state_style`].
///
/// Both runtimes (`DeclarativeApp` and `SceneApp`) call this, so a widget
/// resolves its states identically no matter which one is driving it.
pub fn apply_state_styles(
    element: &mut Element,
    hovered_id: &Option<String>,
    pressed_id: &Option<String>,
) {
    apply_state_styles_inner(element, hovered_id, pressed_id, false);
}

/// hover で地の色を `text_primary` へ寄せる割合。
const HOVER_TINT: f32 = 0.08;
/// 押下で寄せる割合。hover より一段深い。
const ACTIVE_TINT: f32 = 0.14;

/// [`StateStyle::theme_tint`] が立っていて `background` が空の hover / active に、
/// テーマから塗りを入れる。
///
/// `view()` の直後、`StyleAnimator` と [`apply_state_styles`] より**前に**呼ぶ
/// (どちらも `background` を読むので)。地の色はこの時点の `style.background`。
///
/// - 地が透明 → `hover_bg` / `select_bg`
/// - 地に色がある (`.accent()` / `.bg()`) → その色を `text_primary` へ
///   [`HOVER_TINT`] / [`ACTIVE_TINT`] だけ寄せる。文字色の方へ寄せるので、
///   暗いテーマでは明るく、明るいテーマでは暗くなる。
pub fn resolve_theme_tints(element: &mut Element, theme: &crate::AppTheme) {
    let base = element.style.background;
    if let Some(h) = element.hover_style.as_deref_mut()
        && h.theme_tint && h.background.is_none() {
            h.background = Some(if base.a <= 0.0 {
                theme.hover_bg
            } else {
                base.lerp(theme.text_primary.with_alpha(base.a), HOVER_TINT)
            });
        }
    if let Some(a) = element.active_style.as_deref_mut()
        && a.theme_tint && a.background.is_none() {
            a.background = Some(if base.a <= 0.0 {
                theme.select_bg
            } else {
                base.lerp(theme.text_primary.with_alpha(base.a), ACTIVE_TINT)
            });
        }
    for child in &mut element.children {
        resolve_theme_tints(child, theme);
    }
}

/// これ以上のコントラストがあれば、文字として読める (WCAG AA の本文)。
const READABLE: f32 = 4.5;
/// 読みやすくはないが、見えてはいる。既定の白をそのまま残してよい下限。
const VISIBLE: f32 = 2.0;

/// [`Element::color`] を書いていない文字 (`text()` と `button()` のラベル) に色を入れる。
///
/// 以前は白で固定だった。明るいテーマで色を書き忘れると、白い地に白で描かれて
/// **見えない** — コンパイルも実行も通り、画面を見るまで気づかない。
///
/// 地は、その文字を囲む箱の塗りを外から順に重ねた色で、いちばん下はテーマの `bg`。
/// その上で読める色を、次の順に選ぶ:
///
/// 1. テーマの `text_primary`。テーマ自身の面 (`surface` など) の上では必ずこれ
/// 2. 白。`.accent()` のボタンのように、テーマと違う色で塗った所は今までどおり
/// 3. 黒。白も見えない所 (黄色や白で塗った札)
///
/// 画像の上は場所で色が違うので地が分からず、白のままにする。兄弟として後ろに敷いた
/// 箱も地に数えない。どちらも [`Element::color`] を書くこと。
///
/// `view()` の直後、`StyleAnimator` と [`apply_state_styles`] より**前に**呼ぶ
/// (どちらも `color` を読むので)。
pub fn resolve_text_colors(element: &mut Element, theme: &crate::AppTheme) {
    // 淡い配色のテーマは、自分の面の上でも READABLE に届かないことがある。そこで白に
    // 化けないよう、「テーマ自身の面の上と同じくらい読める」なら足りることにする。
    let enough = [theme.bg, theme.surface, theme.elevated, theme.hover_bg, theme.select_bg]
        .into_iter()
        .map(|face| theme.text_primary.contrast_ratio(face.over(theme.bg)))
        .fold(READABLE, f32::min);
    color_text_over(element, theme.text_primary, enough, Some(theme.bg));
}

/// `under` = 親の地の色。`None` なら分からない。
fn color_text_over(element: &mut Element, themed: Color, enough: f32, under: Option<Color>) {
    let style = &mut element.style;
    let fill = if crate::build::has_gradient(style) {
        style.background.lerp(style.gradient_end, 0.5)
    } else {
        style.background
    };
    let ground = match element.kind {
        ElementKind::Image { .. } => None,
        _ => crate::build::backdrop_under(under, fill, false),
    };
    let draws_text = matches!(element.kind, ElementKind::Text { .. } | ElementKind::Button { .. });
    // `style.color` を直に書いた色も残す (白だけは既定と見分けられない)。
    if draws_text
        && !style.color_set
        && style.color == Color::WHITE
        && let Some(ground) = ground
    {
        style.color = if themed.contrast_ratio(ground) >= enough {
            themed
        } else if Color::WHITE.contrast_ratio(ground) >= VISIBLE {
            Color::WHITE
        } else {
            Color::BLACK
        };
    }
    for child in &mut element.children {
        color_text_over(child, themed, enough, ground);
    }
}

/// `inherited_disabled` = 祖先のどれかが `.disabled(true)` だった。無効な入れ物の
/// 中身は、自分が無効を名乗っていなくても hover / active を当てない
/// (`emit_commands` の当たり判定と同じ継承)。
fn apply_state_styles_inner(
    element: &mut Element,
    hovered_id: &Option<String>,
    pressed_id: &Option<String>,
    inherited_disabled: bool,
) {
    let disabled = inherited_disabled || element.disabled;
    let is_hovered = element
        .id
        .as_deref()
        .is_some_and(|id| hovered_id.as_deref() == Some(id));
    let is_pressed = element
        .id
        .as_deref()
        .is_some_and(|id| pressed_id.as_deref() == Some(id));
    // 無効な要素は hover / active を当てない — 押せないものが押せそうに
    // 見えるのが一番悪い。代わりに disabled_style を畳む (#62)。
    if disabled {
        // 薄さは宣言した要素にだけ畳む。入れ子で重ねると、無効なフォームの中の
        // 無効なボタンだけが二重に薄くなる。
        if element.disabled {
            let Element { style, disabled_style, .. } = element;
            if let Some(d) = disabled_style.as_ref() {
                // `animated = false` で畳む = 色や不透明度も即時に当てる。
                // hover / active で animated を立てるのは「StyleAnimator が
                // バネで補間しているから上書きするな」という意味だが、
                // animator に無効状態という概念は無い。ここで譲ると、
                // `button()` の既定の薄さが `transitions` を持つせいで
                // 永久に当たらない = 押せないボタンが押せる見た目のまま残る。
                fold_state_style(style, d, false);
            }
        }
    } else if is_hovered || is_pressed {
        let animated = !element.transitions.is_empty();
        // style と hover_style/active_style を同時に触るので、フィールド分割で
        // 借用を割る。
        let Element { style, hover_style, active_style, .. } = element;
        if is_hovered
            && let Some(h) = hover_style.as_ref() {
                fold_state_style(style, h, animated);
            }
        if is_pressed
            && let Some(a) = active_style.as_ref() {
                fold_state_style(style, a, animated);
            }
    }
    for child in &mut element.children {
        apply_state_styles_inner(child, hovered_id, pressed_id, disabled);
    }
}

/// Fold one [`StateStyle`] into an [`ElementStyle`].
///
/// `animated` = この要素は `transitions` を持つので `StyleAnimator` がバネで
/// 補間している。その場合、animator が持っているフィールドをここで即値にすると
/// 補間を潰してしまうので飛ばす。
///
/// animator が扱わないフィールド（scale / translate / 角丸 / 影 / レイアウト系）は
/// `transitions` の有無に関わらず即時に反映する — さもないと
/// `.spring_transition()` を足した瞬間に `.active(|s| s.scale(0.95))` が黙って
/// 効かなくなる、という一番たちの悪い形になる。
pub fn fold_state_style(style: &mut ElementStyle, s: &StateStyle, animated: bool) {
    // --- StyleAnimator が扱わない = 常に即時 ---
    if let Some(v) = s.scale { style.scale = v; }
    if let Some(v) = s.translate_x { style.translate_x = v; }
    if let Some(v) = s.translate_y { style.translate_y = v; }
    if let Some(v) = s.corner_radius { style.corner_radius = v; }
    if let Some(v) = s.shadow { style.shadow = v; }
    if let Some(v) = s.gap { style.gap = v; }
    if let Some(v) = s.width { style.width = v; }
    if let Some(v) = s.height { style.height = v; }
    if let Some(v) = s.padding { style.padding = v; }
    // --- ここから下は StyleAnimator の担当 ---
    if animated {
        return;
    }
    if let Some(v) = s.background { style.background = v; }
    if let Some(v) = s.border_color { style.border_color = v; }
    if let Some(v) = s.border_width { style.border_width = v; }
    if let Some(v) = s.opacity { style.opacity = v; }
    if let Some(v) = s.color { style.color = v; }
    if let Some(v) = s.font_size { style.font_size = v; }
}

// ---------------------------------------------------------------------------
// Constructors
// ---------------------------------------------------------------------------

/// Create a div element (generic container).
pub fn div() -> Element {
    Element {
        kind: ElementKind::Div,
        style: Box::default(),
        children: Vec::new(),
        id: None,
        on_click: None,
        on_hover: None,
        focusable: false,
        disabled: false,
        disabled_style: None,
        role: None,
        label: None,
        heading_level: None,
        hover_style: None,
        active_style: None,
        transitions: Vec::new(),
        overlay: false,
        layer: 0,
        tooltip: None,
        drag_data: None,
        drop_zone: false,
        animate_presence: false,
        cursor: None,
        no_select: false,
        window_drag: false,
        window_action: None,
        right_click_through: false,
        size_rules: Vec::new(),
        mask: None,
    }
}

/// grid の入れ物を作る。 `div().grid()` と同じ。
///
/// ```ignore
/// grid()
///     .grid_cols([Track::px(240.0), Track::fr(1.0)])
///     .gap(12.0)
///     .children([sidebar, main])
/// ```
pub fn grid() -> Element {
    div().grid()
}

/// 読み上げ・表示する文字列。[`text`] が受ける型。
///
/// 中身は `Arc<str>`。**組んだツリーから描画結果まで、同じ文字列を
/// 参照カウントで持ち回す**ので、フレームごとの複製が要らない
/// ([#80](https://github.com/Mutafika/sabitori/issues/80))。1 画面に
/// `text()` が数百〜千個ある UI (端末・表・コード) では、ここが効く。
///
/// `&str` / `String` / `&String` / `Cow<str>` から作れるので、書き方は
/// 今までどおり。**`Arc<str>` をそのまま渡せば複製もゼロ**になる:
///
/// ```ignore
/// // セルの文字列をアプリ側で使い回している場合
/// let cell: Arc<str> = self.grid[y][x].clone();   // 参照カウントだけ
/// text(cell)
/// ```
#[derive(Clone, Debug)]
pub struct TextContent(pub std::sync::Arc<str>);

impl From<&str> for TextContent {
    fn from(s: &str) -> Self {
        Self(std::sync::Arc::from(s))
    }
}

impl From<String> for TextContent {
    fn from(s: String) -> Self {
        Self(std::sync::Arc::from(s))
    }
}

impl From<&String> for TextContent {
    fn from(s: &String) -> Self {
        Self(std::sync::Arc::from(s.as_str()))
    }
}

impl From<std::borrow::Cow<'_, str>> for TextContent {
    fn from(s: std::borrow::Cow<'_, str>) -> Self {
        Self(std::sync::Arc::from(s.as_ref()))
    }
}

impl From<std::sync::Arc<str>> for TextContent {
    /// **複製しない。** 参照カウントだけ増える。
    fn from(s: std::sync::Arc<str>) -> Self {
        Self(s)
    }
}

impl From<&std::sync::Arc<str>> for TextContent {
    fn from(s: &std::sync::Arc<str>) -> Self {
        Self(std::sync::Arc::clone(s))
    }
}

/// **等幅の文字の格子を、要素 1 つで描く**
/// ([#102](https://github.com/Mutafika/sabitori/issues/102))。端末・ログビューア・
/// 16 進ダンプ・等幅の表に。詳しくは [`crate::cell_grid`]。
///
/// 大きさは既定で `cols * cell_w` × `rows * cell_h`。`cell_w` は呼ぶ側が
/// ポインタ座標 → セルの変換にも使う値を渡す (`ctx.mono_advance * font_size`
/// など)。字は `.font_size(..)` の大きさで、`.font_family(..)` が無ければ
/// 等幅の書体で描く。選択はできない (呼ぶ側が持つ)。
///
/// ```ignore
/// let cell_w = ctx.mono_advance * 14.0;
/// cell_grid(self.term.grid.clone(), cell_w, 18.0).font_size(14.0)
/// ```
pub fn cell_grid(grid: std::sync::Arc<crate::cell_grid::CellGrid>, cell_w: f32, cell_h: f32) -> Element {
    let (cols, rows) = (grid.cols as f32, grid.rows as f32);
    let mut el = div();
    el.kind = ElementKind::CellGrid(CellGridKind { grid, cell_w, cell_h });
    el.style.width = Dimension::Px(cols * cell_w);
    el.style.height = Dimension::Px(rows * cell_h);
    el.style.monospace = true;
    el.no_select = true;
    el
}

/// Create a text element.
pub fn text(content: impl Into<TextContent>) -> Element {
    Element {
        kind: ElementKind::Text { content: content.into().0 },
        style: Box::default(),
        children: Vec::new(),
        id: None,
        on_click: None,
        on_hover: None,
        focusable: false,
        disabled: false,
        disabled_style: None,
        role: None,
        label: None,
        heading_level: None,
        hover_style: None,
        active_style: None,
        transitions: Vec::new(),
        overlay: false,
        layer: 0,
        tooltip: None,
        drag_data: None,
        drop_zone: false,
        animate_presence: false,
        cursor: None,
        no_select: false,
        window_drag: false,
        window_action: None,
        right_click_through: false,
        size_rules: Vec::new(),
        mask: None,
    }
}

/// Create a polyline element — an open sequence of connected line
/// segments, SDF-rasterized with round joints. Points are logical px
/// relative to the element's layout box (set width/height so it has a
/// box, or place points in absolute-ish coords within a full-size box).
/// Use for charts, sparklines, connectors. Set vertices with `.points`
/// and stroke with `.stroke_width` / `.stroke_color`.
pub fn polyline() -> Element {
    Element {
        kind: ElementKind::Polyline(PolylineKind {
            points: Vec::new(),
            width: 1.5,
            color: Color::TRANSPARENT,
            normalized: false,
        }),
        style: Box::default(),
        children: Vec::new(),
        id: None,
        on_click: None,
        on_hover: None,
        focusable: false,
        disabled: false,
        disabled_style: None,
        role: None,
        label: None,
        heading_level: None,
        hover_style: None,
        active_style: None,
        transitions: Vec::new(),
        overlay: false,
        layer: 0,
        tooltip: None,
        drag_data: None,
        drop_zone: false,
        animate_presence: false,
        cursor: None,
        no_select: false,
        window_drag: false,
        window_action: None,
        right_click_through: false,
        size_rules: Vec::new(),
        mask: None,
    }
}

/// Create a goo element: two rounded rects `a` and `b` (logical px,
/// relative to the element's layout-box origin) filled as a single
/// shape. While the gap between them is under half the smoothing radius
/// they fuse with a liquid neck; further apart they render as two plain
/// rounded rects. Drive `a` / `b` / `.goo_smooth` from an animation to get the
/// "drip out of the pill" morph.
///
/// The element's own box draws nothing and may stay 0×0 — place it with
/// `.pos(x, y)` and express the shapes relative to that point. It paints
/// in tree order like a background, so later siblings and children land
/// on top of it.
///
/// ```ignore
/// goo(pill, popup).goo_radii(14.0, 12.0).goo_smooth(24.0).goo_color(bg)
/// ```
pub fn goo(a: crate::Rect, b: crate::Rect) -> Element {
    Element {
        kind: ElementKind::Goo(Box::new(GooKind {
            a,
            b,
            radius_a: 0.0,
            radius_b: 0.0,
            smooth: 16.0,
            color: Color::TRANSPARENT,
            color_end: None,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            shadow: None,
        })),
        style: Box::default(),
        children: Vec::new(),
        id: None,
        on_click: None,
        on_hover: None,
        focusable: false,
        disabled: false,
        disabled_style: None,
        role: None,
        label: None,
        heading_level: None,
        hover_style: None,
        active_style: None,
        transitions: Vec::new(),
        overlay: false,
        layer: 0,
        tooltip: None,
        drag_data: None,
        drop_zone: false,
        animate_presence: false,
        cursor: None,
        no_select: false,
        window_drag: false,
        window_action: None,
        right_click_through: false,
        size_rules: Vec::new(),
        mask: None,
    }
}

/// Create an arc / ring element.
///
/// Defaults: 270° sweep starting at the bottom-left (tachometer
/// orientation), `value = 0.0`, 8-px thickness, transparent fill +
/// track. Tweak via the builder methods (`.arc_value`,
/// `.arc_thickness`, `.arc_colors`, `.arc_sweep`).
///
/// The element has a default size of 0×0; set width/height (or use a
/// flex parent) so it gets a real bounding box. The renderer fits
/// the arc inside the largest centered square of that bounding box.
pub fn arc() -> Element {
    Element {
        kind: ElementKind::Arc(ArcKind {
            value: 0.0,
            start_angle: std::f32::consts::PI * 0.75,
            sweep_angle: std::f32::consts::PI * 1.5,
            thickness: 8.0,
            fill_color: Color::TRANSPARENT,
            track_color: Color::TRANSPARENT,
        }),
        style: Box::default(),
        children: Vec::new(),
        id: None,
        on_click: None,
        on_hover: None,
        focusable: false,
        disabled: false,
        disabled_style: None,
        role: None,
        label: None,
        heading_level: None,
        hover_style: None,
        active_style: None,
        transitions: Vec::new(),
        overlay: false,
        layer: 0,
        tooltip: None,
        drag_data: None,
        drop_zone: false,
        animate_presence: false,
        cursor: None,
        no_select: false,
        window_drag: false,
        window_action: None,
        right_click_through: false,
        size_rules: Vec::new(),
        mask: None,
    }
}

/// Create an image element.
pub fn image(key: impl Into<String>, data: ImageData) -> Element {
    Element {
        kind: ElementKind::Image { key: key.into(), data },
        style: Box::default(),
        children: Vec::new(),
        id: None,
        on_click: None,
        on_hover: None,
        focusable: false,
        disabled: false,
        disabled_style: None,
        role: None,
        label: None,
        heading_level: None,
        hover_style: None,
        active_style: None,
        transitions: Vec::new(),
        overlay: false,
        layer: 0,
        tooltip: None,
        drag_data: None,
        drop_zone: false,
        animate_presence: false,
        cursor: None,
        no_select: false,
        window_drag: false,
        window_action: None,
        right_click_through: false,
        size_rules: Vec::new(),
        mask: None,
    }
}

/// Create a button element with default interactive styles.
pub fn button(label: impl Into<TextContent>) -> Element {
    let mut style = Box::<ElementStyle>::default();
    style.flex_direction = FlexDirection::Row;
    style.align_items = AlignItems::Center;
    style.justify_content = JustifyContent::Center;
    style.padding = EdgeDimensions::axes(Dimension::Px(8.0), Dimension::Px(16.0));
    style.corner_radius = Corners::all(6.0);

    Element {
        kind: ElementKind::Button { label: label.into().0, accent: None },
        style,
        children: Vec::new(),
        id: None,
        on_click: None,
        on_hover: None,
        focusable: false,
        disabled: false,
        // 押せないボタンは薄くなる — hover/active の既定と同じ考えで、
        // 色に触らず (パレットを知らないので) 不透明度だけ落とす。
        // `.disabled_style()` を書けば丸ごと置き換わる。
        disabled_style: Some(Box::new(StateStyle { opacity: Some(0.45), ..StateStyle::default() })),
        // ボタンは既定で役割を名乗る。 支援技術から「押せるもの」として見える
        // かどうかを、 呼び出し側が毎回書かないで済むように (issue #21)。
        // 名前は中のラベルから取れるので `label` は None のまま。
        role: Some(Role::Button),
        label: None,
        heading_level: None,
        // A button ships with the affordance built in: it lifts a little under
        // the pointer and sinks under the press, and its fill shifts toward
        // the theme. The color can't be fixed here — `button()` doesn't know
        // the palette, and an `.accent()` button would fight a hardcoded tint —
        // so it is left to `theme_tint`, which the runtime resolves against
        // `AppTheme` and this button's own fill (`resolve_theme_tints`).
        //
        // Callers who want something else just override with `.hover()` /
        // `.active()`; those replace these outright (tint included).
        hover_style: Some(Box::new(StateStyle {
            scale: Some(1.02),
            theme_tint: true,
            ..StateStyle::default()
        })),
        active_style: Some(Box::new(StateStyle {
            scale: Some(0.96),
            theme_tint: true,
            ..StateStyle::default()
        })),
        transitions: vec![Transition {
            property: TransitionProperty::All,
            kind: TransitionKind::default(),
        }],
        overlay: false,
        layer: 0,
        tooltip: None,
        drag_data: None,
        drop_zone: false,
        animate_presence: false,
        cursor: None,
        no_select: false,
        window_drag: false,
        window_action: None,
        right_click_through: false,
        size_rules: Vec::new(),
        mask: None,
    }
}

// ---------------------------------------------------------------------------
// Builder methods (chainable)
// ---------------------------------------------------------------------------

impl Element {
    // -- Sizing --

    /// Set width.
    pub fn w(mut self, d: Dimension) -> Self {
        self.style.width = d;
        self
    }

    /// Set height.
    pub fn h(mut self, d: Dimension) -> Self {
        self.style.height = d;
        self
    }

    /// `width: 100%`
    pub fn w_full(mut self) -> Self {
        self.style.width = Dimension::Percent(100.0);
        self
    }

    /// `height: 100%`
    pub fn h_full(mut self) -> Self {
        self.style.height = Dimension::Percent(100.0);
        self
    }

    /// Set min-width.
    pub fn min_w(mut self, d: Dimension) -> Self {
        self.style.min_width = d;
        self
    }

    /// Set min-height.
    pub fn min_h(mut self, d: Dimension) -> Self {
        self.style.min_height = d;
        self
    }

    /// Set max-width.
    pub fn max_w(mut self, d: Dimension) -> Self {
        self.style.max_width = d;
        self
    }

    /// Set max-height.
    pub fn max_h(mut self, d: Dimension) -> Self {
        self.style.max_height = d;
        self
    }

    /// Set both width and height.
    pub fn size(mut self, w: Dimension, h: Dimension) -> Self {
        self.style.width = w;
        self.style.height = h;
        self
    }

    // -- Background / Visual --

    /// Set background color.
    pub fn bg(mut self, color: Color) -> Self {
        self.style.background = color;
        self
    }

    /// ラジアン回転を加える。正 = 画面上時計回り。
    ///
    /// 矩形は中心まわり (細長い rect を回転させて線として使う)、テキストは原点
    /// (左上) まわり — ピボットが違う。詳細は [`ElementStyle::rotation`]。
    pub fn rotation(mut self, radians: f32) -> Self {
        self.style.rotation = radians;
        self
    }

    /// 要素を**中身ごと**回す (ラジアン、画面上で時計回り)。中心まわり。CSS の
    /// `transform: rotate()` と同じく見た目だけで、レイアウトも兄弟も動かない。
    ///
    /// 中身 (背景・枠・子・文字・画像・切り抜き) を先に 1 枚の絵に描いてから回して
    /// 貼るので、どの種類も同じように回る。[`rotation`](Self::rotation) は箱か文字
    /// 1 つだけを回し (中心と原点で軸も違う)、子は回らない。
    ///
    /// 限り:
    /// - 押せる場所 (当たり判定) は回らない。回す前の位置のまま。
    /// - 回す前に窓の外へはみ出していた部分は、回しても出てこない。
    /// - 上の層 ([`layer`](Self::layer)) や上掛け ([`overlay`](Self::overlay)) へ出る
    ///   子孫は、別の並びに描かれるので回らない。
    pub fn rotate(mut self, radians: f32) -> Self {
        self.style.rotate = radians;
        self
    }

    /// 要素を**中身ごと**ぼかす。CSS の `filter: blur(px)` と同じく `px` は
    /// ガウスの標準偏差 (論理 px)。ピントの移動、奥の層、入場の「ぼけから
    /// くっきり」に。
    ///
    /// [`rotate`](Self::rotate) と同じく中身を先に 1 枚の絵に描き、貼る前にぼかす
    /// (一緒に使えば、ぼかしてから回す)。限りも同じ (当たり判定はそのまま、
    /// 窓の外にあった部分は入ってこない、上の層・上掛けへ出る子孫はぼけない)。
    /// 幅が大きいほど重い (画面全体の大きさで 2 回描き直す)。
    pub fn blur(mut self, px: f32) -> Self {
        self.style.blur = px;
        self
    }

    /// 箱の**後ろ**をぼかす — 窓の後ろに見えているデスクトップや他の窓を、
    /// 磨りガラス越しのように見せる。[`blur`](Self::blur) が要素の中身をぼかす
    /// のに対し、こちらは中身の下に敷く。
    ///
    /// ぼかすのは OS (macOS の `NSVisualEffectView`) で、窓の描画の下に箱の形
    /// (位置・大きさ・角の丸み・不透明度) で敷く。そのため:
    /// - 窓が透明 (sabitori の `DeclarativeApp::transparent`) でないと見えない。
    /// - 要素自身の塗りはぼかしの**上**に描くので、透けて見える色にする
    ///   (不透明な塗りだとぼかしは隠れる)。
    /// - 箱が回る・中身ごと拡大する ([`rotate`](Self::rotate) / [`zoom`](Self::zoom))
    ///   ときは、ぼかしは元の箱のまま。角の丸みは 4 隅で一番大きいものを使う。
    /// - macOS 以外では何もしない。
    pub fn backdrop_blur(mut self, material: BackdropBlur) -> Self {
        self.style.backdrop_blur = Some(material);
        self
    }

    /// 中身ごと描いた絵を、下にどう重ねるか (CSS の `mix-blend-mode`)。光・炎・
    /// 粒子は [`BlendMode::Add`] / [`BlendMode::Screen`] で明るく重ね、影や紙の質感は
    /// [`BlendMode::Multiply`] で暗く重ねる。
    ///
    /// [`rotate`](Self::rotate) と同じく中身を先に 1 枚の絵に描いてから重ねる (限りも
    /// 同じ)。
    pub fn blend(mut self, mode: BlendMode) -> Self {
        self.style.blend = mode;
        self
    }

    /// 中身ごと描いた**絵を**、中心まわりに `k` 倍する。カメラの寄り・引きに使う。
    ///
    /// [`scaled`](Self::scaled) は字や線を拡大した大きさで描き直すので、ゆっくり
    /// 動かすと字が画素の刻みで揺れる (字は画素に合わせて作った画像のため)。こちらは
    /// 普通の大きさで 1 枚の絵に描いてから、その絵を伸び縮みさせるので、どれだけ
    /// ゆっくりでも滑らかに動く。代わりに、大きく寄ると少しぼやける。
    ///
    /// [`rotate`](Self::rotate) と同じく中身を先に 1 枚の絵に描く (限りも同じ: 押せる
    /// 場所はそのまま、窓の外にあった部分は入ってこない)。
    pub fn zoom(mut self, k: f32) -> Self {
        self.style.zoom = k;
        self
    }

    /// `mask` の不透明な所だけを見せる (CSS の `mask`)。`mask` はこの要素と同じ大きさの
    /// 箱の中に、左上を合わせて組まれる (子とは別に組むので、この要素の大きさも子の
    /// 並びも変えない)。文字の形に切り抜く・丸く切り抜く・`gradient` で端を消す・
    /// 伸びる箱でワイプして現す、に使う。
    ///
    /// マスクの色は使わず、不透明度だけを見る。マスクそのものは描かれず、押せも
    /// しない。[`rotate`](Self::rotate) と同じく中身を先に 1 枚の絵に描く (限りも
    /// 同じ)。2 回呼ぶと後の物が効く。
    pub fn mask(mut self, mask: Element) -> Self {
        self.mask = Some(Box::new(mask));
        self
    }

    /// 文字を 1 字ずつ動かす。`motions[i]` が `i` 字目 (`chars()` の順、空白も数える)
    /// の動き。足りない分は動かさない。跳ねる・散る・1 字ずつ現れる、のような文字の
    /// アニメに使う。字の並びと折り返しは動かす前のまま (見た目だけ)。
    ///
    /// 文字の要素だけに効く。字の位置は回す前・ずらす前のまま押せる。
    /// 縦書きにする。字は上から下へ、列は右から左へ並び、改行か箱の高さで次の列へ
    /// 送る。句読点・括弧は縦書きの形 (句読点は升目の右上)、長音記号と半角の英数字は
    /// 90° 回し、小さい仮名は右上へ寄せる。列の間は `line_height` (既定 1.6 字)。
    ///
    /// 高さを決めておけば (`.h(..)`)、収まらない字は次の列へ送られる。決めなければ
    /// 段落 (改行) ごとに 1 列。字の選択・検索のハイライト・リンクには対応していない。
    /// [`per_glyph`](Self::per_glyph) は使える (字の番号は横書きと同じ `chars()` の順)。
    pub fn vertical(mut self) -> Self {
        self.style.vertical = true;
        self
    }

    pub fn glyph_motion(mut self, motions: Vec<GlyphMotion>) -> Self {
        self.style.glyph_motion = Some(motions.into());
        self
    }

    /// [`glyph_motion`](Self::glyph_motion) を、字の番号 `i` と字数 `n` から作る。
    /// 文字の要素でなければ何もしない。
    ///
    /// ```ignore
    /// // 1 字ずつ 0.05 秒ずらして下から跳ねて入る
    /// text("Hello").per_glyph(|i, _| {
    ///     let s = spring(t - i as f32 * 0.05, fps);
    ///     GlyphMotion { dy: (1.0 - s) * 40.0, opacity: s.min(1.0), ..Default::default() }
    /// })
    /// ```
    pub fn per_glyph(self, f: impl Fn(usize, usize) -> GlyphMotion) -> Self {
        let n = match &self.kind {
            ElementKind::Text { content } => content.chars().count(),
            _ => return self,
        };
        let motions = (0..n).map(|i| f(i, n)).collect();
        self.glyph_motion(motions)
    }

    /// Set a linear gradient background.
    /// `angle` is in radians (0 = left→right, PI/2 = top→bottom).
    pub fn gradient(mut self, from: Color, to: Color, angle: f32) -> Self {
        self.style.background = from;
        self.style.gradient_end = to;
        self.style.gradient_angle = angle;
        self.style.gradient_kind = GradientKind::Linear;
        self
    }

    /// Radial gradient background: `inner` at the center, `outer` at the
    /// farthest corner (a circle, not stretched to the box's aspect).
    pub fn radial_gradient(self, inner: Color, outer: Color) -> Self {
        self.radial_gradient_at(inner, outer, 0.5, 0.5)
    }

    /// [`radial_gradient`](Self::radial_gradient) centered at (`cx`, `cy`),
    /// as fractions of the box (`0.0, 0.0` = top-left, `1.0, 1.0` =
    /// bottom-right; outside the box works too). `outer` lands on the
    /// corner farthest from the center.
    pub fn radial_gradient_at(mut self, inner: Color, outer: Color, cx: f32, cy: f32) -> Self {
        self.style.background = inner;
        self.style.gradient_end = outer;
        self.style.gradient_kind = GradientKind::Radial { cx, cy };
        self
    }

    /// Film grain over this element's fill: each device pixel is nudged
    /// brighter or darker by up to `amount / 2` of perceived brightness
    /// (`0.03`–`0.08` reads as film), evenly from shadows to highlights. Also breaks up banding in dark gradients. Text
    /// and children are not grained — put it on the background. The pattern
    /// is fixed; change it every frame with [`grain_seed`](Self::grain_seed)
    /// for moving grain in a reel.
    pub fn grain(mut self, amount: f32) -> Self {
        self.style.grain.amount = amount;
        self
    }

    /// Pick the grain pattern. Same seed = same pattern; pass the frame
    /// number to make the grain crawl like film.
    pub fn grain_seed(mut self, seed: u32) -> Self {
        self.style.grain.seed = seed;
        self
    }

    /// Set corner radius (all corners).
    ///
    /// A radius larger than the box is clamped at build time the way CSS
    /// clamps `border-radius`, so the pill idiom `rounded(Px(999.0))` draws a
    /// pill instead of nothing.
    ///
    /// `Percent` is **not** resolved against the box: the value is taken as
    /// pixels. Use `Px`, or `Px(999.0)` for a pill.
    pub fn rounded(mut self, d: Dimension) -> Self {
        let r = match d {
            Dimension::Px(v) => v,
            Dimension::Percent(v) => v, // taken as px — see the note above
            Dimension::Auto => 0.0,
        };
        self.style.corner_radius = Corners::all(r);
        self
    }

    /// Set corner radius with a raw f32 (pixels).
    ///
    /// Clamped to the box at build time, so `rounded_px(999.0)` is a pill.
    pub fn rounded_px(mut self, r: f32) -> Self {
        self.style.corner_radius = Corners::all(r);
        self
    }

    /// Set per-corner radius.
    pub fn corner_radius(mut self, corners: Corners<f32>) -> Self {
        self.style.corner_radius = corners;
        self
    }

    /// Set border.
    pub fn border(mut self, width: f32, color: Color) -> Self {
        self.style.border_width = width;
        self.style.border_color = color;
        self
    }

    /// Set border width only.
    pub fn border_width(mut self, width: f32) -> Self {
        self.style.border_width = width;
        self
    }

    /// Set border color only.
    pub fn border_color(mut self, color: Color) -> Self {
        self.style.border_color = color;
        self
    }

    /// Set box shadow.
    pub fn shadow(mut self, shadow: BoxShadow) -> Self {
        self.style.shadow = Some(shadow);
        self
    }

    /// Quick shadow: `shadow_sm()` for a subtle elevation.
    pub fn shadow_sm(mut self, color: Color) -> Self {
        self.style.shadow = Some(BoxShadow {
            color,
            offset: Point::new(0.0, 2.0),
            blur: 4.0,
            spread: 0.0,
        });
        self
    }

    /// Quick shadow: `shadow_md()` for medium elevation.
    pub fn shadow_md(mut self, color: Color) -> Self {
        self.style.shadow = Some(BoxShadow {
            color,
            offset: Point::new(0.0, 4.0),
            blur: 8.0,
            spread: 0.0,
        });
        self
    }

    /// Glow effect (centered shadow with no offset).
    pub fn glow(mut self, color: Color, radius: f32) -> Self {
        self.style.shadow = Some(BoxShadow {
            color,
            offset: Point::ZERO,
            blur: radius,
            spread: 0.0,
        });
        self
    }

    /// Subtle glow (30% alpha, 8px blur).
    pub fn glow_sm(self, color: Color) -> Self {
        self.glow(color.with_alpha(0.3), 8.0)
    }

    /// Set opacity (0.0 = transparent, 1.0 = opaque).
    pub fn opacity(mut self, v: f32) -> Self {
        self.style.opacity = v;
        self
    }

    /// Set object-fit mode for Image elements.
    pub fn object_fit(mut self, fit: ObjectFit) -> Self {
        self.style.object_fit = fit;
        self
    }

    // -- Padding --

    /// Set padding (all sides).
    pub fn p(mut self, d: Dimension) -> Self {
        self.style.padding = EdgeDimensions::all(d);
        self
    }

    /// Set padding with a raw f32 (pixels).
    pub fn p_px(mut self, v: f32) -> Self {
        self.style.padding = EdgeDimensions::all(Dimension::Px(v));
        self
    }

    /// Set horizontal padding.
    pub fn px_pad(mut self, d: Dimension) -> Self {
        self.style.padding.left = d;
        self.style.padding.right = d;
        self
    }

    /// Set vertical padding.
    pub fn py(mut self, d: Dimension) -> Self {
        self.style.padding.top = d;
        self.style.padding.bottom = d;
        self
    }

    /// Set padding-top.
    pub fn pt(mut self, d: Dimension) -> Self {
        self.style.padding.top = d;
        self
    }

    /// Set padding-right.
    pub fn pr(mut self, d: Dimension) -> Self {
        self.style.padding.right = d;
        self
    }

    /// Set padding-bottom.
    pub fn pb(mut self, d: Dimension) -> Self {
        self.style.padding.bottom = d;
        self
    }

    /// Set padding-left.
    pub fn pl(mut self, d: Dimension) -> Self {
        self.style.padding.left = d;
        self
    }

    // -- Margin --

    /// Set margin (all sides).
    pub fn m(mut self, d: Dimension) -> Self {
        self.style.margin = EdgeDimensions::all(d);
        self
    }

    /// Set margin with a raw f32 (pixels).
    pub fn m_px(mut self, v: f32) -> Self {
        self.style.margin = EdgeDimensions::all(Dimension::Px(v));
        self
    }

    /// Set horizontal margin.
    pub fn mx(mut self, d: Dimension) -> Self {
        self.style.margin.left = d;
        self.style.margin.right = d;
        self
    }

    /// Set vertical margin.
    pub fn my(mut self, d: Dimension) -> Self {
        self.style.margin.top = d;
        self.style.margin.bottom = d;
        self
    }

    /// Set margin-top.
    pub fn mt(mut self, d: Dimension) -> Self {
        self.style.margin.top = d;
        self
    }

    /// Set margin-right.
    pub fn mr(mut self, d: Dimension) -> Self {
        self.style.margin.right = d;
        self
    }

    /// Set margin-bottom.
    pub fn mb(mut self, d: Dimension) -> Self {
        self.style.margin.bottom = d;
        self
    }

    /// Set margin-left.
    pub fn ml(mut self, d: Dimension) -> Self {
        self.style.margin.left = d;
        self
    }

    // -- Flex layout --

    /// Set flex direction to column.
    pub fn flex_col(mut self) -> Self {
        self.style.flex_direction = FlexDirection::Column;
        self
    }

    /// Set flex direction to row.
    pub fn flex_row(mut self) -> Self {
        self.style.flex_direction = FlexDirection::Row;
        self
    }

    /// Set flex direction.
    pub fn flex_direction(mut self, dir: FlexDirection) -> Self {
        self.style.flex_direction = dir;
        self
    }

    /// Set flex wrap.
    pub fn flex_wrap(mut self, wrap: FlexWrap) -> Self {
        self.style.flex_wrap = wrap;
        self
    }

    /// Enable wrapping.
    pub fn wrap(mut self) -> Self {
        self.style.flex_wrap = FlexWrap::Wrap;
        self
    }

    /// Set flex grow.
    pub fn grow(mut self, v: f32) -> Self {
        self.style.flex_grow = v;
        self
    }

    /// Shortcut: `flex: 1 1 0%` (Tailwind `flex-1`).
    ///
    /// Sets `flex_grow: 1` AND `flex_basis: 0` so the item's share of the
    /// parent's main axis is computed from *free space*, not from its own
    /// content size. The basis-0 part is what makes
    /// `flex_1().scroll(id)` work without an explicit height: with
    /// the old `flex_basis: auto` behavior the scroll container's flex base
    /// size was its full content height, so it overflowed its slot (and
    /// squeezed its siblings) instead of scrolling. Use `.grow(1.0)` if you
    /// explicitly want grow-from-content behavior.
    pub fn flex_1(mut self) -> Self {
        self.style.flex_grow = 1.0;
        self.style.flex_basis = Dimension::Px(0.0);
        self
    }

    /// Set the flex base size (CSS `flex-basis`). Default `Auto`.
    pub fn basis(mut self, d: Dimension) -> Self {
        self.style.flex_basis = d;
        self
    }

    /// Set flex shrink.
    pub fn shrink(mut self, v: f32) -> Self {
        self.style.flex_shrink = v;
        self
    }

    /// Set gap between children (pixels).
    pub fn gap(mut self, v: f32) -> Self {
        self.style.gap = v;
        self
    }

    /// Set align-items.
    pub fn align_items(mut self, a: AlignItems) -> Self {
        self.style.align_items = a;
        self
    }

    /// Shortcut: `align-items: center`.
    pub fn items_center(mut self) -> Self {
        self.style.align_items = AlignItems::Center;
        self
    }

    /// Shortcut: `align-items: start`.
    pub fn items_start(mut self) -> Self {
        self.style.align_items = AlignItems::Start;
        self
    }

    /// Shortcut: `align-items: end`.
    pub fn items_end(mut self) -> Self {
        self.style.align_items = AlignItems::End;
        self
    }

    /// Set justify-content.
    pub fn justify_content(mut self, j: JustifyContent) -> Self {
        self.style.justify_content = j;
        self
    }

    /// Shortcut: `justify-content: center`.
    pub fn justify_center(mut self) -> Self {
        self.style.justify_content = JustifyContent::Center;
        self
    }

    /// Shortcut: `justify-content: space-between`.
    pub fn justify_between(mut self) -> Self {
        self.style.justify_content = JustifyContent::SpaceBetween;
        self
    }

    /// Shortcut: `justify-content: end`.
    pub fn justify_end(mut self) -> Self {
        self.style.justify_content = JustifyContent::End;
        self
    }

    // -- align-self / align-content / aspect-ratio --

    /// この子だけ親の `align_items` から外れる (CSS `align-self`)。
    pub fn align_self(mut self, a: AlignSelf) -> Self {
        self.style.align_self = a;
        self
    }

    /// Shortcut: `align-self: start`.
    pub fn self_start(self) -> Self {
        self.align_self(AlignSelf::Start)
    }

    /// Shortcut: `align-self: center`.
    pub fn self_center(self) -> Self {
        self.align_self(AlignSelf::Center)
    }

    /// Shortcut: `align-self: end`.
    pub fn self_end(self) -> Self {
        self.align_self(AlignSelf::End)
    }

    /// Shortcut: `align-self: stretch`. 親が `items_center()` でも、 これを
    /// 付けた子だけは交差軸いっぱいに伸びる。
    pub fn self_stretch(self) -> Self {
        self.align_self(AlignSelf::Stretch)
    }

    /// grid のセル内での主軸方向の寄せ。 flex では無視される。
    pub fn justify_self(mut self, a: AlignSelf) -> Self {
        self.style.justify_self = a;
        self
    }

    /// 折り返した**行**そのものの配り方 (CSS `align-content`)。
    /// [`Element::wrap`] を付けた入れ物か grid でだけ効く。
    pub fn align_content(mut self, a: AlignContent) -> Self {
        self.style.align_content = Some(a);
        self
    }

    /// grid のセル内での主軸方向の寄せの既定値。 子の `justify_self` が優先。
    pub fn justify_items(mut self, a: AlignItems) -> Self {
        self.style.justify_items = Some(a);
        self
    }

    /// 幅 ÷ 高さの比を固定する (CSS `aspect-ratio`)。
    ///
    /// 片方の辺だけ決めれば、 もう片方がこの比で決まる。 サムネイルを
    /// 16:9 に揃える、 アイコンを正方形に保つ、 といった用途。
    ///
    /// ```ignore
    /// div().w_full().aspect(16.0 / 9.0)   // 幅なりの 16:9
    /// div().h(Px(40.0)).aspect(1.0)       // 40x40 の正方形
    /// ```
    pub fn aspect(mut self, ratio: f32) -> Self {
        self.style.aspect_ratio = Some(ratio);
        self
    }

    // -- Grid --

    /// この要素を grid にする。 列は [`Element::grid_cols`] で引く。
    pub fn grid(mut self) -> Self {
        self.style.display = Display::Grid;
        self
    }

    /// grid の列を引く。 **付けると `display: grid` になる**ので
    /// [`Element::grid`] を別途呼ぶ必要は無い。
    ///
    /// ```ignore
    /// div().grid_cols([Track::px(240.0), Track::fr(1.0)]).gap(12.0)
    /// ```
    pub fn grid_cols(mut self, tracks: impl IntoIterator<Item = Track>) -> Self {
        self.style.display = Display::Grid;
        self.style.grid_template_columns = tracks.into_iter().collect();
        self
    }

    /// **窓の幅がこの区分のときだけ**上書きする
    /// ([#97](https://github.com/Mutafika/sabitori/issues/97))。
    ///
    /// 幅で変わるところを、分岐ではなく**その要素の上に**書ける。`ctx` を部品の
    /// 奥まで渡して `match ctx.size_class()` で木を 2 通り組まなくてよい。
    /// 中身はふつうの builder で、要素に書けることは何でも書ける。ただし
    /// closure は `'static` なので、`ctx` や `&self` は借りられない (必要な値は
    /// `move` で持ち込む)。
    ///
    /// ```ignore
    /// div()
    ///     .grid_cols([Track::fr(1.0), Track::fr(1.0)])
    ///     .at(SizeClass::Compact, |e| e.grid_cols([Track::fr(1.0)]))
    ///     .gap(16.0)
    ///     .at(SizeClass::Compact, |e| e.gap(8.0))
    /// ```
    ///
    /// 区分は窓の幅から決まる [`SizeClass`](crate::SizeClass) (< 640 / < 1040 / それ以上)。
    /// 窓を縮めたり広げたりすると、その場で切り替わる。書いた順に当てるので、
    /// 後に書いた方が勝つ。Tailwind の `md:` のように「この幅**以上**」なら
    /// [`Element::at_least`]、「以下」なら [`Element::at_most`]。
    pub fn at(self, class: crate::SizeClass, apply: impl Fn(Element) -> Element + 'static) -> Self {
        self.size_rule(class, class, apply)
    }

    /// 窓の幅が `class` **以上**のときだけ上書きする。Tailwind の `md:` にあたる:
    ///
    /// ```ignore
    /// // grid-cols-1 md:grid-cols-2
    /// div()
    ///     .grid_cols([Track::fr(1.0)])
    ///     .at_least(SizeClass::Medium, |e| e.grid_cols([Track::fr(1.0), Track::fr(1.0)]))
    /// ```
    pub fn at_least(
        self,
        class: crate::SizeClass,
        apply: impl Fn(Element) -> Element + 'static,
    ) -> Self {
        self.size_rule(class, crate::SizeClass::Expanded, apply)
    }

    /// 窓の幅が `class` **以下**のときだけ上書きする。
    pub fn at_most(
        self,
        class: crate::SizeClass,
        apply: impl Fn(Element) -> Element + 'static,
    ) -> Self {
        self.size_rule(crate::SizeClass::Compact, class, apply)
    }

    fn size_rule(
        mut self,
        from: crate::SizeClass,
        to: crate::SizeClass,
        apply: impl Fn(Element) -> Element + 'static,
    ) -> Self {
        self.size_rules.push(SizeRule { from, to, apply: std::rc::Rc::new(apply) });
        self
    }

    /// grid の行を引く。 [`Element::grid_cols`] と同じく `display: grid` になる。
    pub fn grid_rows(mut self, tracks: impl IntoIterator<Item = Track>) -> Self {
        self.style.display = Display::Grid;
        self.style.grid_template_rows = tracks.into_iter().collect();
        self
    }

    /// 自動配置の進み方。
    pub fn grid_flow(mut self, flow: GridAutoFlow) -> Self {
        self.style.grid_auto_flow = flow;
        self
    }

    /// この要素が占める列を (開始, 終了) で指定する。
    pub fn col(mut self, start: GridPlacement, end: GridPlacement) -> Self {
        self.style.grid_column = (start, end);
        self
    }

    /// この要素が占める行を (開始, 終了) で指定する。
    pub fn row(mut self, start: GridPlacement, end: GridPlacement) -> Self {
        self.style.grid_row = (start, end);
        self
    }

    /// 列を `n` 本ぶんまたぐ。 開始位置は自動。
    pub fn col_span(mut self, n: u16) -> Self {
        self.style.grid_column = (GridPlacement::Span(n), GridPlacement::Auto);
        self
    }

    /// 行を `n` 本ぶんまたぐ。 開始位置は自動。
    pub fn row_span(mut self, n: u16) -> Self {
        self.style.grid_row = (GridPlacement::Span(n), GridPlacement::Auto);
        self
    }

    // -- Stacking --

    /// 兄弟の中での重なり順。 大きいほど手前に描かれ、 クリックも先に取る。
    /// 既定は `0` で、 同値なら書いた順 (後ろが手前)。
    ///
    /// # 親は飛び越えない
    ///
    /// **効くのは同じ親を持つ兄弟の中だけ**。 `z(999)` を書いても、 親より
    /// 手前の要素の上には出ない。 CSS の重なり文脈と同じ制約で、 sabitori では
    /// 親の `overflow_hidden` によるクリップが子に効いている以上、 これを
    /// 破ると「クリップの外に描かれる要素」が生まれてしまう。
    ///
    /// 木を飛び越えて最前面に出したいなら [`Element::overlay`] — ポップアップや
    /// コンテキストメニューはそちら。
    ///
    /// ```ignore
    /// // 重なった丸を、書いた順と逆に見せる
    /// div().children([
    ///     avatar(a).z(3),
    ///     avatar(b).z(2),
    ///     avatar(c).z(1),
    /// ])
    /// ```
    pub fn z(mut self, z: i32) -> Self {
        self.style.z_index = z;
        self
    }

    /// Set overflow behavior.
    ///
    /// # スクロールさせたいなら [`Element::scroll`] を使うこと
    ///
    /// `.overflow(Overflow::Scroll)` は**生の逃げ道**で、 スクロール位置を持つ主体が
    /// 決まらない。 id が無ければランタイムは状態を引けないので管理対象にならず、
    /// ホイールも慣性も効かないまま「クリップだけされる箱」になる。
    ///
    /// ```ignore
    /// div().scroll("rows").flex_1().flex_col().children(rows)      // ランタイムが位置を持つ
    /// div().scroll_manual(0.0, self.y).flex_col().children(rows)   // アプリが位置を持つ
    /// ```
    ///
    /// 0.4.0 より前の `.overflow_scroll()` は上の 2 つに分かれた。 どちらでもない
    /// `.overflow(Overflow::Scroll)` は、 スクロールの主体を自分で書く場合だけ使う。
    pub fn overflow(mut self, o: Overflow) -> Self {
        self.style.overflow = o;
        self
    }

    /// Set overflow to hidden.
    pub fn overflow_hidden(mut self) -> Self {
        self.style.overflow = Overflow::Hidden;
        self
    }

    /// スクロールコンテナにする。 位置はランタイムが `id` をキーに保持し、
    /// ホイール・慣性・バウンスも面倒を見る。
    ///
    /// ```ignore
    /// div().scroll("rows").flex_1().flex_col().children(rows)
    /// ```
    ///
    /// **`id` を引数で要求するのは、 スクロール状態のキーが要るから。** 以前の
    /// `.overflow_scroll()` は id を省けて、 省いた場合はツリー上の位置
    /// (`__scroll:0.2.1`) から id を合成していた。 が、 その id は**兄弟が 1 つ
    /// 増減しただけで変わる**ので、 条件付きレンダリングでヘッダが出入りすると
    /// 別の状態を引いてスクロール位置が 0 に飛んだ (issue #14)。 安定した名前を
    /// 書かせる方に倒した。
    ///
    /// `id` はこの要素の [`Element::id`] そのもの。 `on_click` などのルーティングに
    /// 使う id と共用になるので、 別々の名前を付けることはできない。
    ///
    /// 位置をアプリ側で持ちたい場合は [`Element::scroll_manual`]。
    pub fn scroll(mut self, id: impl Into<String>) -> Self {
        self.style.overflow = Overflow::Scroll;
        self.style.scroll_owner = ScrollOwner::Runtime;
        self.id = Some(id.into());
        self
    }

    /// スクロールコンテナにするが、 位置は**アプリが持つ**。 ランタイムは
    /// `scroll_x` / `scroll_y` に一切触れない。
    ///
    /// ```ignore
    /// div().scroll_manual(0.0, self.sidebar_scroll).flex_col().children(items)
    /// ```
    ///
    /// ホイールは届かないので、 `DeclarativeApp::on_scroll_xy` などで受けて自分で
    /// 値を進めること。 慣性やバウンスも自前になる。 仮想リストのように
    /// 「行の描画自体をオフセットから決める」 実装向け。
    ///
    /// 大半の用途では [`Element::scroll`] の方が短く、 挙動も揃う。
    pub fn scroll_manual(mut self, x: f32, y: f32) -> Self {
        self.style.overflow = Overflow::Scroll;
        self.style.scroll_owner = ScrollOwner::App;
        self.style.scroll_x = x;
        self.style.scroll_y = y;
        self
    }

    /// Draw a scrollbar thumb in `thumb` color at this scroll container's
    /// right edge whenever its content overflows vertically. Only meaningful
    /// together with `.scroll(id)` / `.scroll_manual(x, y)`. Indicator only (not draggable);
    /// hidden while the content fits the viewport.
    pub fn scrollbar(mut self, thumb: Color) -> Self {
        self.style.scrollbar_thumb = Some(thumb);
        self
    }

    /// 帯を**掴んで動かせる**ようにする。`.scrollbar(色)` と併せて使う。
    ///
    /// つまみを摘まめば指から逃げず、帯の空いた所を押せばそこへ飛ぶ。
    /// 掴める幅は `lane` px（右端から内側へ）── 描かれる 4px を狙わせるのは
    /// 細すぎるので、既定は [`crate::scrollbar::DEFAULT_LANE`]。
    ///
    /// **押しはランタイムが食う**ので、帯の上の押しは `on_click` へ渡らない
    /// （一覧の帯を掴んだだけで絵が選ばれる、が起きない）。menu のような
    /// overlay が手前にある時は overlay が勝つ。
    pub fn scrollbar_grab(mut self, lane: f32) -> Self {
        self.style.scrollbar_grab = Some(lane.max(crate::scrollbar::BAR_W));
        self
    }

    /// 指が乗った時と掴んでいる時の色。**掴める物は掴める顔をしている**
    /// ための物で、`.scrollbar_grab` と併せて使う。
    pub fn scrollbar_lit(mut self, hover: Color, held: Color) -> Self {
        self.style.scrollbar_hover = Some(hover);
        self.style.scrollbar_held = Some(held);
        self
    }

    /// [`ScrollbarStyle`](crate::scrollbar::ScrollbarStyle) の 3 つ (帯の色 /
    /// 掴める幅 / 光る色) をまとめて付ける。
    ///
    /// ```ignore
    /// div().scroll("list").scrollbar_style(&ScrollbarStyle::from_theme(&ctx.theme))
    /// ```
    pub fn scrollbar_style(mut self, s: &crate::scrollbar::ScrollbarStyle) -> Self {
        self = self.scrollbar(s.thumb);
        if let Some(lane) = s.grab {
            self = self.scrollbar_grab(lane);
        }
        if let Some((hover, held)) = s.lit {
            self = self.scrollbar_lit(hover, held);
        }
        self
    }

    /// Set position type.
    pub fn position(mut self, p: Position) -> Self {
        self.style.position = p;
        self
    }

    /// Set position to absolute.
    pub fn absolute(mut self) -> Self {
        self.style.position = Position::Absolute;
        self
    }

    /// **文字ごとに前景色を変える** ([#78])。
    ///
    /// 範囲は本文のバイト位置。当たらなかった文字は `color()` の色のまま。
    /// **1 行 1 要素のまま**色が付くので、端末・表・コード・差分のような
    /// 「1 行の中で色が何度も変わる」画面が要素数で潰れない (80×24 の端末で
    /// 1920 要素 → 24 要素)。
    ///
    /// ```ignore
    /// text("ls -la src/")
    ///     .color(fg)
    ///     .color_spans([(0..2, cyan), (3..6, dim), (7..11, blue)])
    /// ```
    ///
    /// シェーピングのキャッシュは色を鍵に含めないので、**色を変えても組み直さない**。
    /// 作り置きした span をそのまま渡すなら [`Element::color_spans_shared`]。
    ///
    /// [#78]: https://github.com/Mutafika/sabitori/issues/78
    pub fn color_spans(mut self, spans: impl IntoIterator<Item = impl Into<ColorSpan>>) -> Self {
        let spans: Vec<ColorSpan> = spans.into_iter().map(Into::into).collect();
        self.style.color_spans = if spans.is_empty() {
            None
        } else {
            Some(std::sync::Arc::from(spans.as_slice()))
        };
        self
    }

    /// [`Element::color_spans`] の、**作り置きをそのまま渡す**版。複製しない。
    ///
    /// 端末のように行ごとの色が前フレームと変わらないことが多い画面で使う。
    pub fn color_spans_shared(mut self, spans: std::sync::Arc<[ColorSpan]>) -> Self {
        self.style.color_spans = (!spans.is_empty()).then_some(spans);
        self
    }

    /// **横スクロールしても置いていかれない** (CSS の `position: sticky` 相当)。
    ///
    /// いちばん近いスクロールの入れ物の横スクロール量を打ち消すので、
    /// 中身が左へ流れても**この要素だけ元の位置に留まる**。ガントチャートの
    /// 車両名の列、表の見出し列がこれ
    /// ([#75](https://github.com/Mutafika/sabitori/issues/75) の 2)。
    ///
    /// ```ignore
    /// div().scroll("gantt").w_full().h_full().flex_col().children(rows)
    /// // 行の中身:
    /// div().flex_row().children([
    ///     div().sticky_x().w(Px(160.0)).child(text(&v.name)),  // 固定
    ///     timeline(v),                                          // 流れる
    /// ])
    /// ```
    ///
    /// これが無かったころは左右 2 枚の表に割る必要があり、**行の高さが中身で
    /// 変わる表では揃えられなかった**。
    ///
    /// 流れてくる中身の**上**に来るよう `z` を 1 に上げる (書いていない場合)。
    /// 上げないと、留まっている列の上を他の列が通り過ぎて隠れる。
    pub fn sticky_x(mut self) -> Self {
        self.style.sticky_x = true;
        if self.style.z_index == 0 {
            self.style.z_index = 1;
        }
        self
    }

    /// **縦スクロールしても置いていかれない。** 表の見出し行に使う。
    /// 詳細は [`Element::sticky_x`]。
    pub fn sticky_y(mut self) -> Self {
        self.style.sticky_y = true;
        if self.style.z_index == 0 {
            self.style.z_index = 1;
        }
        self
    }

    /// **親からはみ出していても知らせない。** わざとはみ出させている要素に付ける。
    ///
    /// レイアウトの後、親の箱 (padding を含む) からはみ出した子は
    /// [`BuildResult::overflows`](crate::build::BuildResult::overflows) に載り、
    /// debug ビルドの画面では目印が描かれる ([#95](https://github.com/Mutafika/sabitori/issues/95))。
    /// `.scroll(..)` / `.overflow_hidden()` の中身、`.absolute()` や
    /// [`Element::anchor_to`] で浮かせた要素は、付けなくても対象外。
    pub fn allow_overflow(mut self) -> Self {
        self.style.allow_overflow = true;
        self
    }

    /// **隠す。** CSS の `display: none` — 描かず、 押せず、 場所も取らない
    /// (中身ごと)。
    ///
    /// 幅で出し分けるのに使う ([#106](https://github.com/Mutafika/sabitori/issues/106))。
    /// Tailwind の `hidden md:block` / `md:hidden` にあたる:
    ///
    /// ```ignore
    /// // 狭い窓では出さない
    /// col.at(SizeClass::Compact, |e| e.hidden())
    /// // 広い窓でだけ出す
    /// col.hidden().at_least(SizeClass::Medium, |e| e.shown())
    /// ```
    ///
    /// 状態で出し分けるだけなら、 要素を木に入れない方が安い (レイアウトの
    /// ノードも作らない)。
    pub fn hidden(mut self) -> Self {
        self.style.hidden = true;
        self
    }

    /// [`Element::hidden`] を取り消す。 `flex` / `grid` の並べ方は元のまま。
    pub fn shown(mut self) -> Self {
        self.style.hidden = false;
        self
    }

    /// **別の要素のすぐ下 (上・左・右) に浮かせる。**
    ///
    /// 位置はレイアウトが終わってから相手の箱を見て決まるので、`view()` の中で
    /// 相手の座標を知る必要が無い。開いた最初のフレームから正しい位置に出る。
    /// 画面の端で収まらなければ反対側へ折り返す。
    ///
    /// ```ignore
    /// // トリガーと、その下に開くメニュー。メニューは `overlay` に置く。
    /// div().id("plan").child(text("ベーシック"))
    /// div().overlay()
    ///     .anchor_to("plan", Placement::Below)
    ///     .anchor_match_width()
    ///     .children(items)
    /// ```
    ///
    /// **相手の id が同じフレームのツリーに無ければ何も起きない** —
    /// 要素は自分の `pos()` のまま出る (前フレームの位置に飛ばない)。
    ///
    /// 絶対配置になるので、親のフレックスの流れからは外れる。
    pub fn anchor_to(mut self, id: impl Into<String>, placement: Placement) -> Self {
        self.style.position = Position::Absolute;
        self.style.anchor = Some(Box::new(Anchor {
            to: id.into(),
            placement,
            gap: 4.0,
            match_width: false,
        }));
        self
    }

    /// [`Element::anchor_to`] の相手との隙間 (px、既定 4.0)。
    pub fn anchor_gap(mut self, gap: f32) -> Self {
        if let Some(a) = self.style.anchor.as_mut() {
            a.gap = gap;
        }
        self
    }

    /// [`Element::anchor_to`] の相手と同じ幅にする。
    ///
    /// ドロップダウンのメニューはトリガーと幅が揃っていないと崩れて見える。
    /// 幅はレイアウトを決めてから分かるので、**この指定があるときだけ**
    /// レイアウトをもう一度回す (無ければ費用はゼロ)。
    pub fn anchor_match_width(mut self) -> Self {
        if let Some(a) = self.style.anchor.as_mut() {
            a.match_width = true;
        }
        self
    }

    /// Set absolute position (top, left) in pixels. Implies absolute positioning.
    pub fn pos(mut self, left: f32, top: f32) -> Self {
        self.style.position = Position::Absolute;
        self.style.inset_left = Dimension::Px(left);
        self.style.inset_top = Dimension::Px(top);
        self
    }

    /// Set a visual-only X translation in px. Layout (taffy) is unaffected;
    /// the element's render rect and hit region are simply shifted, so
    /// siblings stay in place. Designed for spring-driven hover anims.
    pub fn tx(mut self, x: f32) -> Self {
        self.style.translate_x = x;
        self
    }

    /// Set a visual-only Y translation in px. See [`Element::tx`].
    pub fn ty(mut self, y: f32) -> Self {
        self.style.translate_y = y;
        self
    }

    /// Set both X and Y visual translation in px. See [`Element::tx`].
    pub fn xlate(mut self, x: f32, y: f32) -> Self {
        self.style.translate_x = x;
        self.style.translate_y = y;
        self
    }

    /// Set a visual-only uniform scale about the element's center. Layout is
    /// unaffected (siblings stay put) and the whole subtree scales with it —
    /// see [`ElementStyle::scale`]. `1.0` = no scaling.
    pub fn scaled(mut self, factor: f32) -> Self {
        self.style.scale = factor;
        self
    }

    // -- Text --

    /// Set text color.
    ///
    /// 書かなければ、下の地で読めるテーマの色になる ([`resolve_text_colors`])。
    pub fn color(mut self, c: Color) -> Self {
        self.style.color = c;
        self.style.color_set = true;
        self
    }

    /// Set font size (pixels).
    pub fn font_size(mut self, size: f32) -> Self {
        self.style.font_size = size;
        self
    }

    /// Set bold.
    pub fn bold(mut self) -> Self {
        self.style.bold = true;
        self
    }

    /// Set an explicit font weight (100–900), overriding `bold`. Common values:
    /// 300 light, 400 regular, 500 medium, 600 semibold, 700 bold. The face must
    /// provide the weight (system sans/mono do); otherwise cosmic-text picks the
    /// nearest available.
    pub fn font_weight(mut self, weight: u16) -> Self {
        self.style.font_weight = Some(weight);
        self
    }

    /// Add inter-glyph tracking in logical px. Positive spreads letters
    /// (spaced eyebrows / caps), negative tightens (large display headings).
    pub fn letter_spacing(mut self, px: f32) -> Self {
        self.style.letter_spacing = px;
        self
    }

    /// Set line height as a multiple of the font size (CSS unitless
    /// `line-height`). `1.0` is snug; `1.5`–`1.6` is comfortable body copy.
    /// Unset (default) = 1.4.
    pub fn line_height(mut self, mult: f32) -> Self {
        self.style.line_height = Some(mult);
        self
    }

    /// Use monospace font.
    pub fn mono(mut self) -> Self {
        self.style.monospace = true;
        self
    }

    /// 斜体にする。 face に斜体が無ければ cosmic-text が傾けて代用する
    /// (合成斜体)。 日本語フォントは斜体を持たないのが普通なので、 和文は
    /// ほぼ合成になる。
    pub fn italic(mut self) -> Self {
        self.style.italic = true;
        self
    }

    /// 折り返した行の揃え方 (CSS `text-align`)。
    ///
    /// **効くのは折り返しが起きたときだけ**。 1 行しか無いテキスト要素は箱が
    /// 中身ぴったりなので揃える余白が無く、 見た目は変わらない。 その場合は
    /// 幅を与える (`.w_full()`) か、 親の [`Element::justify_center`] を使う。
    pub fn text_align(mut self, a: TextAlign) -> Self {
        self.style.text_align = a;
        self
    }

    /// Shortcut: `text-align: center`。 折り返す前提の段落向け。
    pub fn text_center(self) -> Self {
        self.text_align(TextAlign::Center)
    }

    /// Shortcut: `text-align: end` (日本語 / 英語なら右)。
    pub fn text_right(self) -> Self {
        self.text_align(TextAlign::End)
    }

    /// Shape this element's text in a specific named font family, overriding
    /// the generic (and any app-preferred) family. The face must be loaded in
    /// the renderer's font DB (system fonts are by default); an unknown name
    /// falls back through cosmic-text's normal fallback chain. Word-style font
    /// pickers use this to preview each row in its own face.
    pub fn font_family(mut self, name: impl Into<String>) -> Self {
        self.style.font_family = Some(name.into());
        self
    }

    /// Clamp wrapped text to at most `n` lines. The text wraps
    /// naturally within the element's computed width; if the
    /// wrapped output would exceed `n` lines, the last visible line
    /// gets truncated and `…` appended. Pass `0` to remove the
    /// clamp and restore unlimited wrap (the default).
    ///
    /// Most useful on `text(...)` elements inside a sized card
    /// where you want a preview that grows up to a known cap:
    ///
    /// ```ignore
    /// text(long_string).max_lines(2)  // up to 2 lines, then "…"
    /// ```
    pub fn max_lines(mut self, n: u32) -> Self {
        self.style.max_lines = if n == 0 { None } else { Some(n) };
        self
    }

    /// Paint background highlight rects behind the glyphs of the given byte
    /// ranges — Word-style find-in-page highlight. The ranges and colors are
    /// carried in [`HighlightSpec`]; the runtime resolves them to per-line
    /// rects using the same glyph hitboxes the text-selection system uses, so
    /// they track wrapping and CJK shaping exactly. Drawn below the text and
    /// above the element background. No-op on elements without text.
    ///
    /// ```ignore
    /// text(body).highlight(HighlightSpec {
    ///     ranges: vec![(4, 6), (20, 22)],
    ///     color: hit_bg,
    ///     current: Some(0),
    ///     current_color: active_bg,
    /// })
    /// ```
    ///
    /// **Calls accumulate.** One [`HighlightSpec`] paints one background color
    /// across its ranges (plus a second color for the single `current` range),
    /// which is all find-in-page needs. Text that carries two independent
    /// colorings at once — a new/old comparison where deletions are red and
    /// insertions are green, interleaved through one sentence — needs one spec
    /// per coloring:
    ///
    /// ```ignore
    /// text(body)
    ///     .highlight(HighlightSpec { ranges: deleted,  color: del_bg, ..Default::default() })
    ///     .highlight(HighlightSpec { ranges: inserted, color: add_bg, ..Default::default() })
    /// ```
    ///
    /// Specs paint in call order, so a later one covers an earlier one where
    /// their ranges overlap. Keeping the text a single element — rather than
    /// splitting it into one element per colored run — is the point: wrapping
    /// and CJK shaping stay intact because the runtime only lays rects behind
    /// glyphs it already positioned.
    pub fn highlight(mut self, spec: HighlightSpec) -> Self {
        self.style.highlight.push(spec);
        self
    }

    /// Mark byte ranges of this text element as clickable + hoverable in-body
    /// links. A pointer press inside a range dispatches `on_click(id)`; a
    /// `tooltip` shows on hover; the range is underlined in its `color`. The
    /// runtime resolves ranges to rects via the same glyph hitboxes as
    /// find-in-page highlight, so links track wrapping/CJK shaping. Used for
    /// 条文リンク in flowing 本文. No-op on elements without text.
    pub fn link_ranges(mut self, ranges: Vec<LinkRange>) -> Self {
        self.style.link_ranges = Some(ranges);
        self
    }

    // -- Button-specific --

    /// Set accent color (button background).
    pub fn accent(mut self, color: Color) -> Self {
        if let ElementKind::Button { ref mut accent, .. } = self.kind {
            *accent = Some(color);
        }
        // Also set as background for convenience
        self.style.background = color;
        self
    }

    // -- Identity --

    /// Set element ID for event dispatch (click/hover identification).
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Set the mouse cursor shown while hovering this element. Use
    /// `Cursor::Pointer` for buttons / clickable tiles; leave unset to
    /// inherit from ancestors / fall back to the platform default.
    pub fn cursor(mut self, cursor: Cursor) -> Self {
        self.cursor = Some(cursor);
        self
    }

    /// Opt this element and its entire subtree out of text selection —
    /// the CSS `user-select: none` equivalent.
    ///
    /// Put it on chrome (toolbars, sidebars, table headers, status bars) so
    /// that dragging inside a panel doesn't smear a selection highlight over
    /// every label. It inherits, so one call on the panel root covers the
    /// whole panel; prose stays selectable because you don't set it there.
    ///
    /// To kill selection app-wide instead, return `false` from
    /// `DeclarativeApp::text_selection_enabled`.
    ///
    /// **押した瞬間に反応させたい部品にも付ける** (#111)。押せる要素の中の
    /// 選べる文字を押すと、クリックは離すまで待つ (動かさずに離せばクリック、
    /// ドラッグすれば文字の選択)。メニュー・選択肢・窓の見出し (つかんで窓を
    /// 動かす) のように押した瞬間に動いてほしい所は、これで文字を選べなく
    /// すると今までどおり押した瞬間に鳴る。組み込みの部品は付けてある。
    pub fn no_select(mut self) -> Self {
        self.no_select = true;
        self
    }

    // -- Arc parameters (no-op on non-Arc elements) --

    /// Set the active fill fraction `[0, 1]` of an arc element.
    pub fn arc_value(mut self, v: f32) -> Self {
        if let ElementKind::Arc(a) = &mut self.kind {
            a.value = v.clamp(0.0, 1.0);
        }
        self
    }

    /// Set the donut band thickness (logical px) of an arc element.
    pub fn arc_thickness(mut self, t: f32) -> Self {
        if let ElementKind::Arc(a) = &mut self.kind {
            a.thickness = t.max(0.0);
        }
        self
    }

    /// Set both fill (active) and track (inactive) colors of an arc.
    pub fn arc_colors(mut self, fill: Color, track: Color) -> Self {
        if let ElementKind::Arc(a) = &mut self.kind {
            a.fill_color = fill;
            a.track_color = track;
        }
        self
    }

    /// Override the angular extent of an arc. `start` and `sweep` are
    /// in radians (screen-space convention, y grows downward). Default
    /// is `start = 0.75π` (bottom-left), `sweep = 1.5π` (270°
    /// tachometer style).
    pub fn arc_sweep(mut self, start: f32, sweep: f32) -> Self {
        if let ElementKind::Arc(a) = &mut self.kind {
            a.start_angle = start;
            a.sweep_angle = sweep.max(0.0);
        }
        self
    }

    // -- Polyline parameters (no-op on non-Polyline elements) --

    /// Set the vertices of a polyline. Points are logical px relative to
    /// the element's layout box origin.
    pub fn points(mut self, pts: impl Into<Vec<(f32, f32)>>) -> Self {
        if let ElementKind::Polyline(p) = &mut self.kind {
            p.points = pts.into();
        }
        self
    }

    /// Set the stroke width (logical px) of a polyline.
    pub fn stroke_width(mut self, w: f32) -> Self {
        match &mut self.kind {
            ElementKind::Polyline(p) => p.width = w.max(0.0),
            ElementKind::Path(p) => p.stroke_width = w.max(0.0),
            _ => {}
        }
        self
    }

    // -- Path (no-op on non-Path elements) --

    fn path_mut(&mut self) -> Option<&mut crate::path::PathKind> {
        match &mut self.kind {
            ElementKind::Path(p) => Some(p),
            _ => None,
        }
    }

    fn path_cmd(mut self, c: crate::path::PathCmd) -> Self {
        if let Some(p) = self.path_mut() {
            p.cmds.push(c);
        }
        self
    }

    /// パス: 新しい輪郭を (`x`, `y`) から始める。
    pub fn move_to(self, x: f32, y: f32) -> Self {
        self.path_cmd(crate::path::PathCmd::MoveTo(x, y))
    }

    /// パス: (`x`, `y`) まで直線。
    pub fn line_to(self, x: f32, y: f32) -> Self {
        self.path_cmd(crate::path::PathCmd::LineTo(x, y))
    }

    /// パス: 制御点 (`cx`, `cy`) の 2 次ベジェで (`x`, `y`) まで。
    pub fn quad_to(self, cx: f32, cy: f32, x: f32, y: f32) -> Self {
        self.path_cmd(crate::path::PathCmd::QuadTo(cx, cy, x, y))
    }

    /// パス: 制御点 (`c1x`, `c1y`)・(`c2x`, `c2y`) の 3 次ベジェで (`x`, `y`) まで。
    pub fn cubic_to(self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) -> Self {
        self.path_cmd(crate::path::PathCmd::CubicTo(c1x, c1y, c2x, c2y, x, y))
    }

    /// パス: 今の輪郭を始点へ閉じる。
    pub fn close_path(self) -> Self {
        self.path_cmd(crate::path::PathCmd::Close)
    }

    /// パス: SVG の `d` 属性を足す (`M L H V C S Q T A Z` と相対形)。読めない所が
    /// あれば、そこまでを足して残りは捨てる (アイコンを丸ごと貼るとき用)。
    pub fn svg_path(mut self, d: &str) -> Self {
        let cmds = match crate::path::parse_svg(d) {
            Ok(c) => c,
            Err(_) => {
                // 読めた所までは使う。読めない手前までをもう一度読む手間は掛けず、
                // 先頭から 1 字ずつ縮めずに、エラーの位置で切る。
                partial_svg(d)
            }
        };
        if let Some(p) = self.path_mut() {
            p.cmds.extend(cmds);
        }
        self
    }

    /// パス: 塗る色。
    pub fn fill(mut self, color: Color) -> Self {
        if let Some(p) = self.path_mut() {
            p.fill = Some(color);
        }
        self
    }

    /// パス: 塗りを偶奇の規則にする (SVG の `fill-rule="evenodd"`)。既定は非ゼロ。
    pub fn fill_even_odd(mut self) -> Self {
        if let Some(p) = self.path_mut() {
            p.even_odd = true;
        }
        self
    }

    /// パス: 線の色と太さ (論理 px)。
    pub fn stroke(mut self, color: Color, width: f32) -> Self {
        if let Some(p) = self.path_mut() {
            p.stroke = Some(color);
            p.stroke_width = width.max(0.0);
        }
        self
    }

    /// パス: 線を全長の `start..end` (割合) の所だけ引く。`end` を 0 → 1 に動かせば、
    /// 線が描かれていくアニメになる。塗りには効かない。
    pub fn trim(mut self, start: f32, end: f32) -> Self {
        if let Some(p) = self.path_mut() {
            p.trim = (start, end);
        }
        self
    }

    /// パス: 点線にする (`on` px 描いて `off` px 空ける)。
    pub fn dash(mut self, on: f32, off: f32) -> Self {
        if let Some(p) = self.path_mut() {
            p.dash = Some((on, off));
        }
        self
    }

    /// パス: 座標系 (SVG の `viewBox`)。この範囲を要素の箱いっぱいに、縦横比を保って
    /// 引き伸ばす (真ん中に寄せる)。線の太さも同じ倍率で太る。
    pub fn view_box(mut self, x: f32, y: f32, w: f32, h: f32) -> Self {
        if let Some(p) = self.path_mut() {
            p.view_box = Some((x, y, w, h));
        }
        self
    }

    /// Set the stroke color of a polyline.
    /// 点を**箱に対する割合** (`0.0..=1.0`) として読む。
    ///
    /// `view()` の中では要素の幅が分からない (レイアウトはあとに走る) ので、
    /// 0〜100% のグラフは割合で渡すほうが素直に書ける。リサイズにもそのまま
    /// 追随する ([#75](https://github.com/Mutafika/sabitori/issues/75) の 11)。
    ///
    /// ```ignore
    /// polyline()
    ///     .points_normalized(rates.iter().enumerate()
    ///         .map(|(i, r)| (i as f32 / (n - 1) as f32, 1.0 - r / 100.0)))
    ///     .stroke_width(2.0)
    /// ```
    ///
    /// y は**下向き**なので、上が 100% のグラフは `1.0 - 値` を渡す。
    pub fn points_normalized(mut self, pts: impl IntoIterator<Item = (f32, f32)>) -> Self {
        if let ElementKind::Polyline(p) = &mut self.kind {
            p.points = pts.into_iter().collect();
            p.normalized = true;
        }
        self
    }

    pub fn stroke_color(mut self, c: Color) -> Self {
        if let ElementKind::Path(p) = &mut self.kind {
            p.stroke = Some(c);
        }
        if let ElementKind::Polyline(p) = &mut self.kind {
            p.color = c;
        }
        self
    }

    // -- Goo parameters (no-op on non-Goo elements) --

    /// Set the corner radii of a goo element's two shapes.
    pub fn goo_radii(mut self, a: f32, b: f32) -> Self {
        if let ElementKind::Goo(g) = &mut self.kind {
            g.radius_a = a.max(0.0);
            g.radius_b = b.max(0.0);
        }
        self
    }

    /// Set the smooth-union radius (logical px) of a goo element. The
    /// shapes start to fuse once their gap is below `k / 2`; larger values
    /// reach further and make a fatter neck. `0` draws a plain union.
    pub fn goo_smooth(mut self, k: f32) -> Self {
        if let ElementKind::Goo(g) = &mut self.kind {
            g.smooth = k.max(0.0);
        }
        self
    }

    /// Set the fill color of a goo element.
    pub fn goo_color(mut self, c: Color) -> Self {
        if let ElementKind::Goo(g) = &mut self.kind {
            g.color = c;
        }
        self
    }

    /// Fill a goo element with a top-to-bottom gradient over its second
    /// shape (the body); the neck takes `top`.
    pub fn goo_gradient(mut self, top: Color, bottom: Color) -> Self {
        if let ElementKind::Goo(g) = &mut self.kind {
            g.color = top;
            g.color_end = Some(bottom);
        }
        self
    }

    /// Draw a rim of `width` just inside a goo element's fused edge —
    /// it follows the neck, unlike a rect's border.
    pub fn goo_border(mut self, width: f32, color: Color) -> Self {
        if let ElementKind::Goo(g) = &mut self.kind {
            g.border_width = width.max(0.0);
            g.border_color = color;
        }
        self
    }

    /// Cast a drop shadow of a goo element's fused shape. `spread` is
    /// ignored.
    pub fn goo_shadow(mut self, shadow: BoxShadow) -> Self {
        if let ElementKind::Goo(g) = &mut self.kind {
            g.shadow = Some(shadow);
        }
        self
    }

    // -- Children --

    /// Add a single child.
    pub fn child(mut self, child: Element) -> Self {
        self.children.push(child);
        self
    }

    /// Add multiple children.
    pub fn children<I>(mut self, children: I) -> Self
    where
        I: IntoIterator<Item = Element>,
    {
        self.children.extend(children);
        self
    }

    // -- Events --

    /// **呼ばれない。** 渡した処理を動かすランタイムは無く、「押せる場所」になるだけ。
    ///
    /// 押したときの処理は [`Element::click`] に書く。
    #[deprecated(since = "0.67.0", note = "渡した処理は呼ばれない。`.click(ctx, id, |app: &mut App| ..)` を使う")]
    pub fn on_click(mut self, handler: impl FnMut() + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    /// **押されたときにアプリをどう変えるかを、その場に書く。**
    ///
    /// id の割り当てとハンドラの登録を 1 回の呼び出しでやる。 だから
    /// **食い違う場所が存在しない。**
    ///
    /// ```ignore
    /// // view()
    /// div().click(ctx, "save", |app: &mut App| app.saved = true)
    /// ```
    ///
    /// # なぜこれがあるか
    ///
    /// もう一方の書き方は、 `.id("save")` を置いて
    /// [`DeclarativeApp::on_click`] で文字列を突き合わせるもの:
    ///
    /// ```ignore
    /// fn view(..) { div().id("save") }
    /// fn on_click(&mut self, id: &str) {
    ///     if id == "sav" { self.saved = true; }   // ← タイプミス
    /// }
    /// ```
    ///
    /// これは**コンパイルが通り、 押しても何も起きない**。 id を書く場所と
    /// 受ける場所が離れていて、 型が繋いでいないため。 このラウンドで潰し続けた
    /// のとまったく同じ形の失敗で、 いちばん中心の経路に残っていた。
    ///
    /// `click` なら文字列は 1 回しか出てこない。 打ち間違えても、 その要素が
    /// その処理を持つという関係は保たれる。
    ///
    /// # 動的な一覧
    ///
    /// 添字は**捕まえる**。 id から数字を切り出して `parse` するより安全で短い。
    ///
    /// ```ignore
    /// rows.push(
    ///     div().click(ctx, format!("row-{i}"), move |app: &mut App| {
    ///         app.selected = Some(i);
    ///     })
    /// );
    /// ```
    ///
    /// # 型注釈
    ///
    /// 引数の `|app: &mut App|` は書く必要がある (どのアプリ型かはここからしか
    /// 分からないため)。
    ///
    /// ⚠️ **違う型を書いてもコンパイルは通り、押しても何も起きない** (`ViewContext` は
    /// アプリの型を型では持っていないため)。設定だけを持つ構造体を触りたいときも、
    /// 受け取るのはアプリ: `|app: &mut App| app.settings.dark = true`。debug ビルドでは、
    /// 押さなくてもその要素が画面に出た時点でログに出る ([`ViewChecks`](crate::ViewChecks))。
    ///
    /// # 併用
    ///
    /// [`DeclarativeApp::on_click`] も従来どおり呼ばれる (こちらが先)。
    /// 混在しても壊れないので、 既存のコードは触らなくてよい。
    pub fn click<A: 'static>(
        self,
        ctx: &crate::ViewContext,
        id: impl Into<String>,
        handler: impl Fn(&mut A) + 'static,
    ) -> Self {
        let id = id.into();
        ctx.checks.click_takes::<A>(&id);
        ctx.register_action(
            id.clone(),
            std::rc::Rc::new(move |any: &mut dyn std::any::Any| {
                // 降ろすのはここだけ。 アプリ側に `downcast` は出てこない。
                if let Some(app) = any.downcast_mut::<A>() {
                    handler(app);
                }
            }),
        );
        let mut clickable = self.id(id);
        // 「押すと動く」の印 (`HitRegion::has_click_handler`)。処理そのものは上で結んであり、
        // これは呼ばれない。
        clickable.on_click = Some(Box::new(|| {}));
        clickable
    }

    /// **呼ばれない。** 渡した処理を動かすランタイムは無い。
    ///
    /// 見た目を変えるなら [`Element::hover`]、乗った・外れたを知るなら
    /// `DeclarativeApp::on_hover_change`。
    #[deprecated(since = "0.67.0", note = "渡した処理は呼ばれない。見た目は `.hover(|s| ..)`、知らせは `DeclarativeApp::on_hover_change` を使う")]
    pub fn on_hover(mut self, handler: impl FnMut() + 'static) -> Self {
        self.on_hover = Some(Box::new(handler));
        self
    }

    /// 支援技術に伝える役割を設定する。
    ///
    /// ```ignore
    /// div().role(Role::Button).label("閉じる").click(ctx, "close", |app: &mut App| app.close())
    /// ```
    ///
    /// 嘘の役割は無いより悪い。 迷ったら設定しない ([`Role::Group`] 扱い)。
    pub fn role(mut self, role: Role) -> Self {
        self.role = Some(role);
        self
    }

    /// 支援技術が読み上げる名前を設定する (ARIA の `aria-label` 相当)。
    ///
    /// 中の文字がそのまま名前になるなら不要。 **アイコンだけのボタンや画像**の
    /// ように見た目から名前が取れないものに付ける。
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// 見出しにする。 `level` は 1 が最上位。
    pub fn heading(mut self, level: u8) -> Self {
        self.role = Some(Role::Heading);
        self.heading_level = Some(level);
        self
    }

    /// Mark this element as focusable. Needs an id: focus is kept by id.
    pub fn focusable(mut self) -> Self {
        self.focusable = true;
        self
    }

    // -- Hover / Active state styles --

    /// Set hover style overrides via a closure. Needs an id (`.id(..)` or
    /// `.click(ctx, id, ..)`): the runtime remembers what the pointer is over by id.
    /// ```ignore
    /// div().id("card").bg(surface).hover(|s| s.bg(surface_hover).scale(1.02))
    /// ```
    pub fn hover(mut self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self {
        self.hover_style = Some(Box::new(f(StateStyle::default())));
        self
    }

    /// Set active (pressed) style overrides via a closure. Needs an id, like
    /// [`Element::hover`].
    /// ```ignore
    /// div().id("card").bg(surface).active(|s| s.bg(surface_active).scale(0.98))
    /// ```
    pub fn active(mut self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self {
        self.active_style = Some(Box::new(f(StateStyle::default())));
        self
    }

    /// 無効にする (HTML の `disabled`)。
    ///
    /// ```ignore
    /// button("保存").disabled(self.saving).click(ctx, "save", App::save)
    /// div().disabled(true).child(text("送信中…"))
    /// ```
    ///
    /// 無効な要素は:
    ///
    /// - `click` / `on_click` が**鳴らない**。押下は吸うので、下に居る親の
    ///   クリックが代わりに鳴ることもない (ブラウザと同じ)。
    /// - `hover` / `active` のスタイルが当たらない。代わりに
    ///   [`disabled_style`](Self::disabled_style) が畳まれる
    ///   (`button()` は既定で薄くなる)。
    /// - Tab のフォーカス送りから外れ、クリックでもフォーカスが入らない。
    /// - カーソルが [`Cursor::NotAllowed`] になる。
    ///
    /// 右クリック (`on_right_click`) は通る — コンテキストメニューは
    /// 「操作」ではないため。
    ///
    /// 引数は `bool` なので、送信中フラグをそのまま渡せる。ボタンごとに
    /// 「busy なら click を付けない」分岐を書くと、1 か所忘れた所が
    /// 二重送信になる ([#62](https://github.com/Mutafika/sabitori/issues/62))。
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 無効なときのスタイル上書き。`hover` / `active` と同じ形。
    /// ```ignore
    /// div().bg(accent).disabled_style(|s| s.bg(muted).color(text_dim))
    /// ```
    pub fn disabled_style(mut self, f: impl FnOnce(StateStyle) -> StateStyle) -> Self {
        self.disabled_style = Some(Box::new(f(StateStyle::default())));
        self
    }

    /// Mark this element as a click target (it needs an id for that). Bundles the standard
    /// affordance — pointer cursor on hover, a small scale-up + caller-
    /// supplied bg shift on hover, a tiny scale-down on active (press).
    /// No transitions: snap by default. If you want the change to
    /// animate smoothly, chain `.spring_transition(k, c)` after.
    ///
    /// `hover_bg` is left to the caller because the right hover color
    /// is a design call — destructive actions usually want a red,
    /// neutral actions a subtle surface shift.
    ///
    /// ```ignore
    /// div().id("dismiss")
    ///     .w(Px(22.0)).h(Px(22.0))
    ///     .pressable(palette.surface_container_high)
    ///     .children([text("×")])
    /// ```
    pub fn pressable(self, hover_bg: Color) -> Self {
        self.cursor(Cursor::Pointer)
            .hover(move |s| s.scale(1.1).bg(hover_bg))
            .active(|s| s.scale(0.95))
    }

    // -- Transitions --

    /// Add a transition for a specific property.
    /// ```ignore
    /// div().transition(TransitionProperty::Background, TransitionKind::Easing {
    ///     duration: 0.3,
    ///     function: EasingFn::EaseOut,
    /// })
    /// ```
    pub fn transition(mut self, property: TransitionProperty, kind: TransitionKind) -> Self {
        self.transitions.push(Transition { property, kind });
        self
    }

    /// Shorthand: transition all properties with a spring.
    /// ```ignore
    /// div().spring_transition(200.0, 20.0)
    /// ```
    pub fn spring_transition(mut self, stiffness: f32, damping: f32) -> Self {
        self.transitions.push(Transition {
            property: TransitionProperty::All,
            kind: TransitionKind::Spring { stiffness, damping },
        });
        self
    }

    /// Shorthand: transition all properties with duration-based easing.
    /// ```ignore
    /// div().ease_transition(0.3, EasingFn::EaseOut)
    /// ```
    pub fn ease_transition(mut self, duration: f32, function: EasingFn) -> Self {
        self.transitions.push(Transition {
            property: TransitionProperty::All,
            kind: TransitionKind::Easing { duration, function },
        });
        self
    }

    // -- Overlay --

    /// Mark this element (and all its children) as overlay content.
    /// Overlay elements render on top of all base-layer content,
    /// preventing text bleed-through from lower elements.
    ///
    /// Also sets `position: Absolute` with `inset: 0,0` so the overlay is
    /// taken out of the parent flex flow (dropping a context menu / popup
    /// into a `flex_col` won't push the main content around) AND anchored
    /// to the parent's top-left corner by default. Callers that want
    /// custom positioning can chain `.pos(x, y)` afterwards.
    pub fn overlay(mut self) -> Self {
        self.overlay = true;
        self.style.position = Position::Absolute;
        self.style.inset_top = Dimension::Px(0.0);
        self.style.inset_left = Dimension::Px(0.0);
        self
    }

    /// この要素と子孫を層 `n` に描く (0 が普通の層、大きいほど手前)。
    ///
    /// 描画は**木の順**なので、重なりは書いた順で決まり、ふつうはこれは要らない。
    /// 後ろに書いた兄弟より手前に出したいときだけ使う。
    ///
    /// `.overlay()` と違って位置は変えない。祖先の切り抜き (`overflow: hidden`) はそのまま効く。
    /// 押す判定も手前の層が先。上掛け (`overlay`) はどの番号よりも手前。
    ///
    /// 層 1 以上に置いた文字は、読み上げでは領域の名前にならない (選択・ページ内検索の
    /// ハイライト・本文中のリンクは主窓で効く)。
    pub fn layer(mut self, n: u8) -> Self {
        self.layer = n;
        self
    }

    // -- Tooltip --

    /// Set tooltip text shown on hover after a short delay.
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    // -- Drag & Drop --

    /// Mark this element as draggable with the given payload data.
    pub fn draggable(mut self, data: impl Into<String>) -> Self {
        self.drag_data = Some(data.into());
        self
    }

    /// Mark this element as a drop zone (accepts dragged items). Needs an id: `on_drop`
    /// tells the app where the item landed by id.
    pub fn droppable(mut self) -> Self {
        self.drop_zone = true;
        self
    }

    /// **窓のつかみどころにする。** 押してドラッグすると窓が動き、ダブルクリック
    /// すると拡大する (macOS はシステム設定の「ウインドウのタイトルバーを
    /// ダブルクリックで」に従う)。
    ///
    /// タイトルバーを自前で描くときの帯に付ける — 中身と一体のタイトルバー
    /// (`DeclarativeApp::titlebar` が `Titlebar::Unified` / `Custom`) や `decorations()` を
    /// `false` にした窓では、これが無いと窓をつかむ所が無い。
    ///
    /// 帯の中の**押せる物** (id・クリック・ドラッグを持つ子) を押したときは
    /// そちらが勝ち、窓が動くのは**空いた所**を押したときだけ。この要素自身の
    /// クリックは鳴らず、押下はアプリにも届かない — OS のタイトルバーと同じで、
    /// 窓をドラッグしている間は OS が離しまで引き取り、押下だけが届いて離しが
    /// 来ない形になるため。
    ///
    /// 効くのは宣言的ランタイム (`run_declarative`) の主窓。
    pub fn window_drag(mut self) -> Self {
        self.window_drag = true;
        self
    }

    /// **押すと窓そのものを操作する。** 最小化・拡大・フルスクリーン・閉じる
    /// ([`WindowAction`]) を、アプリが窓を持たずに頼める — ランタイムがクリックの
    /// その場で窓に掛ける。閉じるは OS の閉じるボタンと同じ道 (アプリの `Drop` も走る)。
    ///
    /// クリックの扱いは普通のボタンと同じで、`.id()` が要る (id の無い要素は
    /// 押す先にならない)。`on_click(id)` も今まで通り届くので、押されたことを
    /// アプリが知りたければそこで見る。
    ///
    /// 決まった見た目 (− □ ✕ や丸 3 つ) で良ければ、sabitori-widgets の
    /// `titlebar_buttons` がこれを付けたボタンを並べる。
    ///
    /// ```ignore
    /// div().id("min").w(Px(40.0)).h(Px(38.0))
    ///     .window_action(WindowAction::Minimize)
    ///     .child(text("−"))
    /// ```
    ///
    /// 効くのは宣言的ランタイム (`run_declarative`) の窓 (主窓と別窓)。web は
    /// フルスクリーンだけが効き、他は何もしない。
    pub fn window_action(mut self, action: WindowAction) -> Self {
        self.window_action = Some(action);
        self
    }

    /// 右クリックをこの要素で止めず、**下の要素へ通す**。
    ///
    /// コンテキストメニューの幕 (sabitori-widgets の `ContextMenuState` は付けてある) のための印。
    /// メニューを開いたまま別の物を右クリックすると、幕ではなくその物に
    /// `on_right_click` が届くので、OS のメニューと同じくその場で開き直せる。
    /// 幕のままだと、ファイラなら「右クリックしたファイルが選ばれず、空白の
    /// メニューが出る」になる。
    ///
    /// 通すのは右クリックだけ。左クリックとホバーは今までどおりこの要素が受ける
    /// (外を押したら閉じる、幕の下には触らせない)。印はこの要素の領域だけで、
    /// 子には移らない — メニューの項目の上の右クリックは項目に当たる。
    pub fn right_click_through(mut self) -> Self {
        self.right_click_through = true;
        self
    }

    /// Enable presence animation (fade in/out when added/removed from tree).
    /// Requires `.id()` to be set for tracking.
    pub fn animate_presence(mut self) -> Self {
        self.animate_presence = true;
        self
    }
}

// ---------------------------------------------------------------------------
// StateStyle builder methods
// ---------------------------------------------------------------------------

impl StateStyle {
    pub fn bg(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    /// 塗りをテーマに任せる ([`StateStyle::theme_tint`])。
    ///
    /// ```ignore
    /// div().id("card").bg(t.surface).hover(|s| s.theme_tint())
    /// ```
    pub fn theme_tint(mut self) -> Self {
        self.theme_tint = true;
        self
    }

    pub fn border_color(mut self, color: Color) -> Self {
        self.border_color = Some(color);
        self
    }

    pub fn border_width(mut self, width: f32) -> Self {
        self.border_width = Some(width);
        self
    }

    pub fn shadow(mut self, shadow: BoxShadow) -> Self {
        self.shadow = Some(Some(shadow));
        self
    }

    pub fn no_shadow(mut self) -> Self {
        self.shadow = Some(None);
        self
    }

    pub fn glow(mut self, color: Color, radius: f32) -> Self {
        self.shadow = Some(Some(BoxShadow {
            color,
            offset: Point::ZERO,
            blur: radius,
            spread: 0.0,
        }));
        self
    }

    pub fn glow_sm(self, color: Color) -> Self {
        self.glow(color.with_alpha(0.3), 8.0)
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = Some(opacity);
        self
    }

    pub fn rounded(mut self, radii: Corners<f32>) -> Self {
        self.corner_radius = Some(radii);
        self
    }

    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = Some(scale);
        self
    }

    pub fn translate_x(mut self, x: f32) -> Self {
        self.translate_x = Some(x);
        self
    }

    pub fn translate_y(mut self, y: f32) -> Self {
        self.translate_y = Some(y);
        self
    }

    pub fn translate(mut self, x: f32, y: f32) -> Self {
        self.translate_x = Some(x);
        self.translate_y = Some(y);
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = Some(gap);
        self
    }

    pub fn w(mut self, d: Dimension) -> Self {
        self.width = Some(d);
        self
    }

    pub fn h(mut self, d: Dimension) -> Self {
        self.height = Some(d);
        self
    }

    pub fn p(mut self, d: Dimension) -> Self {
        self.padding = Some(EdgeDimensions::all(d));
        self
    }

    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }

    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }
}

/// 幅の区分ごとの上書き ([#97](https://github.com/Mutafika/sabitori/issues/97))。
#[cfg(test)]
mod text_color_tests {
    use super::*;
    use crate::AppTheme;

    fn themes() -> [AppTheme; 6] {
        [
            AppTheme::midnight(),
            AppTheme::tokyo_night(),
            AppTheme::catppuccin(),
            AppTheme::nord(),
            AppTheme::dracula(),
            AppTheme::light(),
        ]
    }

    /// `ground` の中に置いた、色を書いていない文字の色。
    fn color_in(ground: Element, theme: &AppTheme) -> Color {
        let mut root = ground.child(text("字"));
        resolve_text_colors(&mut root, theme);
        root.children[0].style.color
    }

    fn card(fill: Color) -> Element {
        div().bg(fill)
    }

    /// テーマの面の上なら、どれだけ淡い配色でもテーマの文字色。白や黒に化けない。
    #[test]
    fn the_theme_color_is_used_on_every_surface_of_every_theme() {
        for theme in themes() {
            assert_eq!(color_in(div(), &theme), theme.text_primary, "塗りの無い箱");
            for face in [theme.bg, theme.surface, theme.elevated, theme.hover_bg, theme.select_bg] {
                assert_eq!(color_in(card(face), &theme), theme.text_primary, "{face:?}");
            }
        }
    }

    /// テーマの文字色では読めない地に置いても、必ず見える。
    #[test]
    fn whatever_the_fill_the_text_can_be_seen() {
        for theme in themes() {
            for hex in ["#ffffff", "#ffe45c", "#2f6fed", "#d13438", "#107c10", "#808080", "#000000"] {
                let fill = Color::from_hex(hex);
                let ratio = color_in(card(fill), &theme).contrast_ratio(fill);
                assert!(ratio >= VISIBLE, "{hex} の上で {ratio}");
            }
        }
    }

    /// 透けた塗りは、下の地と混ぜてから見る。暗いテーマに薄く敷いた白は、まだ暗い。
    #[test]
    fn a_translucent_fill_is_judged_by_what_shows_through() {
        let dark = AppTheme::midnight();
        assert_eq!(color_in(card(Color::WHITE.with_alpha(0.05)), &dark), dark.text_primary);
        assert_eq!(color_in(card(Color::WHITE.with_alpha(0.95)), &dark), Color::BLACK);
    }

    #[test]
    fn a_gradient_counts_as_a_fill() {
        let light = AppTheme::light();
        let deep = div().gradient(Color::from_hex("#1b2a6b"), Color::from_hex("#0b1030"), 90.0);
        assert_eq!(color_in(deep, &light), Color::WHITE);
    }

    /// 画像の上は、どこに何色があるか分からない。今までどおり白。
    #[test]
    fn text_over_an_image_keeps_the_default() {
        let photo = image("photo", ImageData::new(vec![255; 4], 1, 1));
        assert_eq!(color_in(photo, &AppTheme::light()), Color::WHITE);
    }

    /// `style.color` を直に書いた色も、選んだ色として残す。
    #[test]
    fn a_color_set_on_the_style_itself_survives() {
        let mut label = text("字");
        label.style.color = Color::from_hex("#d13438");
        resolve_text_colors(&mut label, &AppTheme::light());
        assert_eq!(label.style.color, Color::from_hex("#d13438"));
    }
}

#[cfg(test)]
mod size_rule_tests {
    use super::*;
    use crate::SizeClass;

    fn form() -> Element {
        div()
            .grid_cols([Track::fr(1.0), Track::fr(1.0)])
            .gap(16.0)
            .at(SizeClass::Compact, |e| e.grid_cols([Track::fr(1.0)]))
            .at(SizeClass::Compact, |e| e.gap(8.0))
    }

    fn folded(mut el: Element, width: f32) -> Element {
        apply_size_rules(&mut el, width);
        el
    }

    #[test]
    fn only_the_matching_class_is_applied() {
        let wide = folded(form(), 1200.0);
        assert_eq!(wide.style.grid_template_columns.len(), 2);
        assert_eq!(wide.style.gap, 16.0);
        let narrow = folded(form(), 500.0);
        assert_eq!(narrow.style.grid_template_columns.len(), 1);
        assert_eq!(narrow.style.gap, 8.0);
    }

    #[test]
    fn the_boundaries_follow_size_class() {
        let cols = |w: f32| folded(form(), w).style.grid_template_columns.len();
        assert_eq!(cols(639.0), 1);
        assert_eq!(cols(640.0), 2);
    }

    /// Tailwind の `md:` = その幅**以上**。
    #[test]
    fn at_least_and_at_most_cover_a_range() {
        let el = || {
            div()
                .p_px(8.0)
                .at_least(SizeClass::Medium, |e| e.p_px(16.0))
                .at_most(SizeClass::Medium, |e| e.flex_col())
        };
        let s = |w: f32| {
            let e = folded(el(), w);
            (e.style.padding.left, e.style.flex_direction)
        };
        assert_eq!(s(500.0), (Dimension::Px(8.0), FlexDirection::Column));
        assert_eq!(s(800.0), (Dimension::Px(16.0), FlexDirection::Column));
        assert_eq!(s(1200.0).0, Dimension::Px(16.0));
        assert_ne!(s(1200.0).1, FlexDirection::Column);
    }

    /// 後に書いた方が勝つ。
    #[test]
    fn later_rules_win() {
        let el = div()
            .at(SizeClass::Compact, |e| e.gap(4.0))
            .at_most(SizeClass::Medium, |e| e.gap(6.0));
        assert_eq!(folded(el, 500.0).style.gap, 6.0);
    }

    /// 子の規則も畳む。親の上書きで足した子の規則も効く。
    #[test]
    fn children_are_folded_after_their_parent() {
        let el = div()
            .child(div().id("a").at(SizeClass::Compact, |e| e.gap(3.0)))
            .at(SizeClass::Compact, |e| {
                e.child(div().id("b").at(SizeClass::Compact, |e| e.gap(5.0)))
            });
        let f = folded(el, 500.0);
        assert_eq!(f.children[0].style.gap, 3.0);
        assert_eq!(f.children[1].style.gap, 5.0);
    }

    /// 畳んだ木には規則が残らない (次のフレームは `view()` が組み直す)。
    #[test]
    fn folded_trees_carry_no_rules() {
        let f = folded(form().child(form()), 500.0);
        assert!(f.size_rules.is_empty());
        assert!(f.children[0].size_rules.is_empty());
    }
}
