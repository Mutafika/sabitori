//! Declarative app runner.
//! Run a GUI app by just returning an Element tree from `view()`.

use crate::input_router::{
    pinch_metrics, PinchGesture, PrimaryInput, TouchDrag, TrackpadPinch, TOUCH_SLOP,
};

use std::sync::Arc;
use web_time::Instant;

use sabitori_core::build::{build_tree_measured, BuildResult};
use sabitori_core::element::Element;
use sabitori_core::ViewContext;
use sabitori_gpu::{GpuRenderer, RingRenderer};
#[cfg(not(target_arch = "wasm32"))]
use sabitori_gpu::{GpuContext, SceneRenderContext};
use sabitori_input::{Delivery, InputEvent, InputEventKind, Key, Modifiers, MouseButton as InputMouseButton, PointerKind, MOUSE_POINTER_ID};
use sabitori_text::TextRenderer;
use sabitori_widgets::TextInputState;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes, WindowId};

use crate::bridge::{OrderedFrame, UiRenderers};
use crate::titlebar::{Titlebar, WindowGesture};
use sabitori_core::{WindowAction, WindowState};

/// 主窓を複数持つ ([`DeclarativeApp::take_new_windows`])。
#[cfg(not(target_arch = "wasm32"))]
mod host;
#[cfg(not(target_arch = "wasm32"))]
use host::Host;

#[cfg(not(target_arch = "wasm32"))]
fn apply_window_icon(window: &winit::window::Window, png: &[u8]) {
    let decoded = match image::load_from_memory(png) {
        Ok(img) => img.to_rgba8(),
        Err(e) => {
            log::warn!("window_icon: PNG decode failed: {e}");
            return;
        }
    };
    let (w, h) = (decoded.width(), decoded.height());
    let rgba = decoded.into_raw();
    match winit::window::Icon::from_rgba(rgba, w, h) {
        Ok(icon) => window.set_window_icon(Some(icon)),
        Err(e) => log::warn!("window_icon: Icon::from_rgba failed: {e}"),
    }
    // macOS dock icon は winit set_window_icon が no-op だが、 配布形態 (.app) の
    // .icns が常に勝つので framework 側では触らない。 dev (cargo run) のドック表示が
    // 欲しいアプリは `macos_configure_window` フックで NSApp.setApplicationIconImage を
    // 自前で叩く想定。
}

/// Simplified app trait using the declarative Element API.
/// Just implement `view()` to describe your UI.
/// Declarative descriptor for a secondary window the app wants open in
/// addition to the primary `view()` window. Extras get their own GPU
/// surface and their own `view_for(key, ctx)` build pass.
///
/// 別窓の中でも、ポインタは主窓と同じ判断で効く: ホバー (`ctx.hovered` と
/// `.hover()` / `.active()` の見た目、`.cursor()`)、管理スクロール (`.scroll(id)` を
/// ホイールで動かす、`.scrollbar_grab()` の帯を掴む)。キーは主窓と同じ道に来る。
/// 押した所・カーソルの下で受けなかったホイール・トラックパッドのピンチ・窓の大きさの変化は
/// [`ExtraInput`] でアプリへ。
/// まだ無いもの: hover の ばね (`transition`)、tooltip、ドラッグ、テキスト選択。
#[derive(Clone, Debug)]
pub struct ExtraWindow {
    /// Stable identifier passed back to `view_for` / `set_extra_window` /
    /// `macos_configure_extra_window` so the app can tell its windows
    /// apart. Must be unique within an `extra_windows()` Vec.
    pub key: String,
    pub title: String,
    pub size: (f32, f32),
    /// Logical-pixel position of the top-left corner, or `None` to let
    /// the OS pick.
    pub position: Option<(f32, f32)>,
    pub min_size: (f32, f32),
    pub transparent: bool,
    pub decorations: bool,
    pub backdrop_blur: Option<BackdropBlur>,
    pub backdrop_blur_top_strip_height: Option<f32>,
    /// Opt this extra into 3D scene rendering (SceneApp-style). When
    /// `true`, the runtime allocates a depth texture and routes the
    /// extra's redraw through `render_scene_then_ui` — the app draws
    /// 3D via `render_extra_scene(key, …)` first, then `view_for(key, …)`
    /// composites a 2D overlay on top with `LoadOp::Load`. Default
    /// `false` keeps the 2D-only fast path.
    pub scene_3d: bool,
    /// 出したときに前に出して焦点を取るか。`false` なら主窓の焦点を奪わない
    /// (Quick Look のような、主窓のキー操作で開け閉めする板)。
    pub active: bool,
    /// ほかの窓より前の層に置く (Quick Look のように主窓の上に浮かせる板)。
    pub on_top: bool,
    /// 縁の内側に大きさを変える持ち手を置く (主窓の [`DeclarativeApp::resize_handles`] と
    /// 同じ形・同じ効き方)。枠の無い板 (`decorations: false`) を人に伸ばし縮みさせたい
    /// ときに置く。`None` (既定) なら置かない。変わった大きさは [`ExtraInput::Resized`] で
    /// 届く。
    pub resize_handles: Option<crate::ResizeHandles>,
}

/// 別窓 (extra window) で起きた入力のうち、アプリに渡すもの。
///
/// キー入力はここに来ない — 別窓に焦点があっても**主窓と同じ道** (`on_input` /
/// `on_focused_input`) に流す。板を押したら Space や Esc が効かなくなる、を防ぐため。
#[derive(Clone, Debug, PartialEq)]
pub enum ExtraInput {
    /// ホイール / トラックパッドのスクロール (論理 px)。符号は winit と同じで、
    /// 正は「上へ戻る」(見ている位置 `scroll_y` からは引く)。
    ///
    /// カーソルの下の管理スクロール (`.scroll(id)`) が受けた分は来ない (主窓の
    /// `on_scroll_xy` と同じ)。
    ///
    /// `x` / `y` は回した時のカーソルの位置 (別窓の論理 px、左上が原点)、`modifiers` は
    /// その時の修飾キー。Cmd+ホイールでカーソルの所を軸に拡大する、が書ける (主窓の
    /// `InputEvent::Wheel` と同じ材料)。
    Wheel { dx: f32, dy: f32, x: f32, y: f32, modifiers: Modifiers },
    /// 主ボタンを押した。`id` はその位置にある一番手前の `.id()` (無ければ `None`)。
    Click { id: Option<String>, x: f32, y: f32 },
    /// トラックパッドのピンチを始めた。`x` / `y` はカーソルの位置 (主窓の
    /// [`DeclarativeApp::on_pinch_start`] と同じく、トラックパッドは中心を持たないので)。
    PinchStart { x: f32, y: f32 },
    /// ピンチの途中。`scale` は**つまみ始めからの累積倍率** (1.0 から。主窓の
    /// [`DeclarativeApp::on_pinch`] と同じ規約)。
    Pinch { scale: f32, x: f32, y: f32 },
    /// ピンチを終えた (指を離した・取り消された)。
    PinchEnd,
    /// 窓の大きさが変わった (論理 px)。縁の持ち手 ([`ExtraWindow::resize_handles`]) や OS で
    /// 人が変えた時も、`extra_windows()` の大きさを変えて変わった時も来る。持ち手を
    /// 引っぱっている間は、動くたびに来る。
    Resized { width: f32, height: f32 },
}

impl Default for ExtraWindow {
    fn default() -> Self {
        Self {
            key: String::new(),
            title: "Sabitori".into(),
            size: (1000.0, 700.0),
            position: None,
            min_size: (1.0, 1.0),
            transparent: false,
            decorations: true,
            backdrop_blur: None,
            backdrop_blur_top_strip_height: None,
            scene_3d: false,
            active: true,
            on_top: false,
            resize_handles: None,
        }
    }
}

pub use sabitori_core::element::BackdropBlur;

/// UI input-capture snapshot, pushed by the runtime to
/// [`DeclarativeApp::on_ui_capture`] before pointer / wheel events are
/// forwarded to the app. The egui
/// `wants_pointer_input()` / `wants_keyboard_input()` pair for hosts that
/// drive their own scene (3D camera, canvas) underneath the sabitori UI:
/// store the latest snapshot and consult it before reacting to raw input.
///
/// ```ignore
/// fn on_ui_capture(&mut self, capture: UiCapture) { self.ui_capture = capture; }
/// fn on_input(&mut self, event: &InputEvent) -> bool {
///     if let InputEvent::PointerPressed { .. } = event {
///         if self.ui_capture.wants_pointer { return false; } // UIが消費 → カメラ操作しない
///         self.camera_drag_start();
///     }
///     false
/// }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiCapture {
    /// The pointer is currently over an interactive UI region
    /// (id-bearing / clickable / hoverable / focusable / drop zone).
    /// Background-only divs don't register hit regions — give panels that
    /// should block the pointer an `.id()`.
    pub wants_pointer: bool,
    /// A focusable element (text input, etc.) currently holds focus, so
    /// keyboard input is being routed to `on_focused_input`. Suppress
    /// app-global shortcuts while this is true.
    pub wants_keyboard: bool,
}

/// アプリからの「ここまでスクロールしてほしい」という要求。
///
/// [`DeclarativeApp::scroll_intents`] が返す。指定した軸だけが動く —
/// `y` だけ書けば横位置はそのまま、`x` だけ書けば縦位置はそのまま。
///
/// # なぜ両軸なのか
///
/// 以前は `(id, y)` の組しか渡せなかった。配車表 (車両 × 時間のガント) で
/// 期間を変えたときに時間軸を左端へ戻す、が**書く手段ごと無かった**。
/// 回避策は「読み直すたびに増える番号を scroll の id に混ぜて、状態ごと
/// 作り直す」で、スクロール位置の記憶が毎回捨てられていた
/// ([#74](https://github.com/Mutafika/sabitori/issues/74))。
///
/// ```ignore
/// fn scroll_intents(&mut self) -> Vec<ScrollIntent> {
///     // 期間を変えたら時間軸だけ左端へ。縦 (車両の並び) は動かさない。
///     std::mem::take(&mut self.reset_timeline)
///         .then(|| ScrollIntent::x("dispatch-timeline", 0.0))
///         .into_iter()
///         .collect()
/// }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct ScrollIntent {
    /// `.scroll(id)` を書いたコンテナの id。
    pub id: String,
    /// 横位置 (px)。`None` なら今の位置のまま。
    pub x: Option<f32>,
    /// 縦位置 (px)。`None` なら今の位置のまま。
    pub y: Option<f32>,
}

impl ScrollIntent {
    /// 縦だけ動かす。
    pub fn y(id: impl Into<String>, y: f32) -> Self {
        Self { id: id.into(), x: None, y: Some(y) }
    }

    /// 横だけ動かす。
    pub fn x(id: impl Into<String>, x: f32) -> Self {
        Self { id: id.into(), x: Some(x), y: None }
    }

    /// 両方動かす。
    pub fn xy(id: impl Into<String>, x: f32, y: f32) -> Self {
        Self { id: id.into(), x: Some(x), y: Some(y) }
    }
}

/// スクロール位置を**その場で差分ずらす**要求。[`DeclarativeApp::scroll_shifts`] が返す。
///
/// [`ScrollIntent`] が「そこへスクロールする」（ばねで動く・目標を置き直す）のに対し、
/// こちらは「見えている中身を動かさないために位置を足す」。仮想化したリストで、
/// 画面より上の行の高さが実測で変わったぶんを打ち消すのに使う（ブラウザの
/// scroll anchoring を、アプリが差分を知っている形で明示的にやる）。
#[derive(Clone, Debug, PartialEq)]
pub struct ScrollShift {
    /// `.scroll(id)` を書いたコンテナの id。
    pub id: String,
    /// 縦にずらす量 (px)。正で下（中身が上へ動く）。
    pub dy: f32,
}

impl ScrollShift {
    /// 縦に `dy` ずらす。
    pub fn y(id: impl Into<String>, dy: f32) -> Self {
        Self { id: id.into(), dy }
    }
}

/// 旧い `(id, y)` の組をそのまま渡せる。`.into()` を足すだけで移行できる。
impl<S: Into<String>> From<(S, f32)> for ScrollIntent {
    fn from((id, y): (S, f32)) -> Self {
        Self::y(id, y)
    }
}

/// アプリ本体。 `view()` だけ実装すれば動く。
///
/// # 描かれないフレームがある
///
/// ランタイムは**誰も要求していないフレームを描かない**
/// ([`lazy_render`](Self::lazy_render) の既定は `true`)。 自前のアニメーターは
/// 見えているので、 スクロールのばね・style・presence・ドラッグ・tooltip の
/// 遅延・組み込み `text_input` のキャレット点滅は放っておいて動く。
///
/// **見えないのはアプリの状態**。 [`tick`](Self::tick) で絵を動かすなら
/// [`is_animating`](Self::is_animating) を上書きすること — 名乗らないと、
/// 次の入力が来るまで画面が止まる。 一度きりの変化なら
/// [`poll_dirty`](Self::poll_dirty)。
///
/// ```ignore
/// fn is_animating(&self) -> bool { true }        // 粒子・スピナー・時計
/// fn tick(&mut self, dt: f32) { self.t += dt; }
/// ```
///
/// # `'static` について
///
/// 要求するのは、 `Element::click` で登録されたハンドラが
/// `&mut dyn Any` 経由でアプリ本体に降りるため。 アプリはランタイムが所有して
/// プロセス寿命まで持つので、 実質的な制約にはならない。
/// 押せる要素の中の文字を押して、この距離 (論理 px) 以内で離したらクリック。
/// 越えたら文字の選択 (#111)。
const CLICK_SLOP: f32 = 4.0;

/// マウスで押したテキスト欄 (`AppState::field_drag`)。
struct FieldDrag {
    id: String,
    /// 押したときの欄の左上 (欄に渡す座標の原点)。
    origin: sabitori_core::Point,
    /// 押した所。
    from: sabitori_core::Point,
    /// ドラッグで選択を伸ばすか (1 回目の押下だけ)。
    extend: bool,
    /// `CLICK_SLOP` より動いたか (動くまではドラッグではなくクリック)。
    moved: bool,
}

/// 窓の中に描く確かめのダイアログ ([`crate::dialog::ask`]) の id。ボタンは
/// `"sabitori::ask::button::{n}"`、箱は `"sabitori::ask::dialog"`。
pub const ASK_DIALOG_ID: &str = "sabitori::ask";

/// [`DeclarativeApp::on_close_requested`] で、何が閉じようとしているか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    /// この窓だけ (OS の閉じるボタン、`.window_action(WindowAction::Close)` のボタン)。
    Window,
    /// アプリごと (macOS の ⌘Q・Dock の「終了」・ログアウト)。
    Quit,
}

pub trait DeclarativeApp: 'static {
    /// Build the UI tree. Called every frame.
    /// Use `ctx.hovered` to check which element the mouse is over.
    fn view(&self, ctx: &ViewContext) -> Element;

    /// Optional overlay element (context menu, modal, tooltip).
    /// Rendered on a separate layer — no text bleed, no layout interference.
    fn overlay_view(&self, _ctx: &ViewContext) -> Option<Element> { None }

    /// Called when an element with an `.id()` is clicked (left button).
    fn on_click(&mut self, _id: &str) {}

    /// Called on the second (and every even-numbered) rapid click on the same
    /// element, right after that click's [`Self::on_click`]. `x`/`y` are logical
    /// coordinates. `id` is `""` for a double-click on empty space (a canvas).
    ///
    /// 「連続」の規則は OS と同じ ([`sabitori_input::ClickCounter`]): 同じボタン、
    /// 前回から 0.5 秒以内、5px 以内 (タッチは 24px)。`on_click` も毎回鳴るので、
    /// 「1 打目で選択・2 打目で開く」はそのまま書ける (ブラウザの `click` /
    /// `dblclick` と同じ順序)。3 連打や、id の無い面での回数そのものは
    /// `InputEvent::PointerPressed` の `click_count` で見る。
    ///
    /// 以前はこの仕組みが無く、`examples/filer.rs` を含む 7 箇所が `Instant` を
    /// 持って自前で数えていた ([#58](https://github.com/Mutafika/sabitori/issues/58))。
    fn on_double_click(&mut self, _id: &str, _x: f32, _y: f32) {}

    /// Called when an element with an `.id()` is right-clicked.
    /// `x`/`y` are logical coordinates for positioning a context menu.
    ///
    /// 右ボタンの押下・解放は先に `InputEvent::PointerPressed` /
    /// `PointerReleased` (`button: Some(MouseButton::Right)`) として
    /// [`Self::on_input`] へ届く。そこで `true` を返すと**これは鳴らない** —
    /// 右ドラッグ (オービット、パン) を取ったアプリの上でコンテキストメニューが
    /// 開くのを止める合図 (#58)。
    fn on_right_click(&mut self, _id: &str, _x: f32, _y: f32) {}

    /// 指で長押し (0.5 秒) して、動かさずに離した。`id` は指の下の要素の id
    /// (右クリックと同じ解決。空白なら `""`)、`x`/`y` は論理座標。
    ///
    /// 長押しは挙動だけで、何にするかはアプリが決める。iPad / Android の長押しの
    /// メニューなら、ここで右クリックのメニューを開いて `true` を返す。
    ///
    /// `true` を返すと「受けた」で、クリックにしない。`false` (既定) なら今までどおり、
    /// 離したときのクリックになる ([`Self::on_input`] の `true` で `on_right_click` を
    /// 止めるのと同じ作り)。
    ///
    /// 鳴らないのは、文字の上で語を選んだとき (#108) と、長押しの後で指を動かした
    /// とき (つかめる要素ならドラッグ)。つかめる要素 (`.draggable()`) は長押しで浮き、
    /// 動かさずに離すとここを聞く: `true` なら落とさずに放す、`false` なら今までどおり
    /// 離した所に落とす。
    fn on_long_press(&mut self, _id: &str, _x: f32, _y: f32) -> bool {
        false
    }

    /// Called when the mouse moves (logical coordinates).
    fn on_pointer_move(&mut self, _x: f32, _y: f32) {}

    /// Called whenever the hovered element changes (including to `None`).
    /// Complements `ctx.hovered` (a per-frame read in `view`) with a push
    /// notification usable from `&mut self` — e.g. a menu bar switching its
    /// open dropdown when the pointer slides to a neighboring label.
    fn on_hover_change(&mut self, _id: Option<&str>) {}

    /// Pushed by the runtime before pointer / wheel input is forwarded,
    /// whenever the capture state changes. See [`UiCapture`]. Hosts with
    /// their own scene input (3D camera) store the snapshot and gate raw
    /// input on it. Default no-op.
    fn on_ui_capture(&mut self, _capture: UiCapture) {}

    /// Called when the left mouse button is released.
    fn on_pointer_up(&mut self) {}

    /// Pushed by the runtime each frame after the UI tree is built, with the
    /// frame's [`BuildResult`](sabitori_core::build::BuildResult). Hosts that
    /// drive their own input (e.g. a slider in a floating panel) can cache the
    /// hit-region rects by id here to map cursor → value without hardcoding
    /// track geometry. Default no-op.
    fn on_build(&mut self, _build: &sabitori_core::build::BuildResult) {}

    /// Optional text-selection colors `(background, foreground)`. When set, the
    /// selection highlight is drawn in `background`, and the selected glyphs are
    /// recolored to `foreground` so they stay legible over it (the macOS
    /// white-on-blue model — a translucent background alone can't guarantee
    /// contrast against arbitrary text colors). `None` (default) keeps the
    /// built-in translucent system-blue highlight and leaves glyph colors
    /// untouched, so every existing app is unchanged. Themed apps return their
    /// per-theme selection pair here.
    fn selection_style(&self) -> Option<(sabitori_core::Color, sabitori_core::Color)> {
        None
    }

    /// Whether pointer drags may select text at all. `true` (default) keeps the
    /// normal behavior; returning `false` kills text selection app-wide — no
    /// anchor is ever set, so nothing is highlighted, recolored, or copied.
    ///
    /// This is the blunt switch for apps that are all chrome and no prose
    /// (dashboards, viewers, editors that draw their own caret): there, a
    /// selection can only ever be an accident of dragging a panel around.
    /// For the common mixed case — prose selectable, chrome not — leave this
    /// alone and mark the chrome with `Element::no_select` instead, which
    /// inherits over a whole subtree.
    fn text_selection_enabled(&self) -> bool {
        true
    }

    /// **選ばれている文字の範囲が変わった** ([#107](https://github.com/Mutafika/sabitori/issues/107))。
    /// `None` = 選択が消えた。ドラッグ中や、選択したままスクロールしている間
    /// (範囲の画面上の位置 `rect` が変わる) は、描くたびに届く。
    ///
    /// 範囲は `ctx.text_selection()` でも読める。こちらは「変わった瞬間」を
    /// 知りたいとき (選択の近くに自前のメニューを出す等) に使う。
    ///
    /// ボタンを押すと、押した瞬間に選択は消える (押したところが文字ではないので)。
    /// 「マーカー」ボタンの `on_click` は選択が消える**前**に呼ばれるので、
    /// ここで覚えておいた範囲をそのまま使える。
    fn on_selection_changed(&mut self, _selection: Option<&sabitori_core::SelectedText>) {}

    /// **選択を消す。** `true` を返すと、次に描く前にランタイムが選択を消す。
    /// マーカーを付けた後など。1 回 `true` を返したら、次からは `false` に戻すこと
    /// ([`Self::take_focus_once`] と同じ取り出し型)。
    fn take_clear_text_selection(&mut self) -> bool { false }

    /// Called when files are dropped onto the window from another app/window.
    ///
    /// 1 回のドロップ分をまとめて 1 回で渡す (winit は 1 ファイルずつ届けるので、
    /// ランタイムが溜めて周回の終わりに渡す)。落とした所の drop zone も欲しければ
    /// [`Self::on_file_drop_at`] を書く。
    fn on_file_drop(&mut self, _paths: Vec<std::path::PathBuf>) {}

    /// 外から落とされたファイル (1 回のドロップ分) と、落とした所にあった drop zone
    /// (`.droppable()` の id。無ければ `None`)。
    ///
    /// ドラッグの最中は `ctx.drag` に [`FILE_DRAG`](sabitori_core::FILE_DRAG) として出て、
    /// `over_drop_zone` がカーソルの下の drop zone を指す — 窓の中のドラッグと同じ書き方で
    /// 入れ先を光らせられる。winit はドラッグ中にカーソルの位置を送らないので、位置は
    /// macOS だけ OS に聞いて取る (他の OS では `None`)。既定は [`Self::on_file_drop`] へ渡す。
    fn on_file_drop_at(&mut self, paths: Vec<std::path::PathBuf>, _target_id: Option<&str>) {
        self.on_file_drop(paths);
    }

    /// Called when files are hovering over the window (drag from outside).
    fn on_file_hover(&mut self, _path: std::path::PathBuf) {}

    /// Called when external file hover is cancelled.
    fn on_file_hover_cancelled(&mut self) {}

    /// Called on scroll (trackpad/mouse wheel). `delta_y` is in logical pixels.
    fn on_scroll(&mut self, _delta_y: f32) {}

    /// Called on scroll (trackpad/mouse wheel) with both axes, in logical
    /// pixels. Fires alongside [`Self::on_scroll`] whenever no managed scroll
    /// container consumes the event. Implement this instead of `on_scroll`
    /// when horizontal deltas matter (e.g. 2D canvas panning).
    ///
    /// ホイール 1 イベントの配り順 (#58):
    ///
    /// 1. `InputEvent::Wheel` として [`Self::on_input`] へ。位置・修飾キー・位相が
    ///    載っているので、Cmd+ホイールのカーソル位置ズームはここで書く。`true` を
    ///    返せばそこで終わり (管理スクロールも動かない)。
    /// 2. カーソル下の管理コンテナ (`.scroll(id)`) のうち、**その向きに動けるもの**。
    ///    内側が端に居れば外側へ。トラックパッドは 1 ジェスチャの間だけ届け先を固定。
    /// 3. どれも動けなければここ (`on_scroll` / `on_scroll_xy`)。
    fn on_scroll_xy(&mut self, _delta_x: f32, _delta_y: f32) {}

    /// Called when a two-finger pinch gesture begins. `center_*` is the
    /// pinch center in logical coordinates.
    ///
    /// 出どころは 2 つあり、 どちらも同じ 3 つのメソッドへ来る (#56):
    ///
    /// - **タッチパネル** — 2 本目の指が触れた時。 `center_*` は 2 指の中点。
    /// - **トラックパッド (macOS)** — winit の `PinchGesture`。 中心を持たない
    ///   イベントなので、 `center_*` は**カーソル位置**になる。
    ///
    /// 受け手が場合分けする必要は無い。 [`Self::on_pinch`] の `scale` の規約も
    /// 両者で揃えてある。
    fn on_pinch_start(&mut self, _center_x: f32, _center_y: f32) {}

    /// Called while a pinch is active. `scale` is the absolute ratio of the
    /// current finger distance to the starting distance (1.0 at start).
    ///
    /// **累積倍率であって増分ではない** — トラックパッド由来の場合も同じ。
    /// winit は増分で配ってくるが、 ランタイム側で積んでから渡している。
    /// `center_*` は [`Self::on_pinch_start`] と同じ規約。
    fn on_pinch(&mut self, _scale: f32, _center_x: f32, _center_y: f32) {}

    /// Called when the pinch gesture ends (a finger lifted, or the trackpad
    /// gesture ended/cancelled).
    fn on_pinch_end(&mut self) {}

    /// Called when mouse back button is pressed. On Android, also for the
    /// back key: the back button or gesture, and a mouse's back button, which
    /// Android sends as that key. Not again while it is held.
    fn on_navigate_back(&mut self) {}

    /// Called when mouse forward button is pressed. On Android, for the
    /// forward key, which a mouse's forward button is sent as.
    fn on_navigate_forward(&mut self) {}

    /// Called for input events. Return `true` if the event was consumed.
    ///
    /// # `true` を返すと何が止まるか
    ///
    /// ランタイムはこのイベントに対する**既定動作を行わない**。 キー押下の場合、
    /// 具体的には次が止まる:
    ///
    /// - Tab / Shift+Tab のフォーカス移動
    /// - Escape のフォーカス解除
    /// - Cmd/Ctrl+C による選択テキストのコピー
    /// - 「コピー以外のキーで選択を解除する」挙動
    ///
    /// 独自のキーバインドを持つアプリ (Tab を補完に使う、 Escape を自前の
    /// モーダル閉じに使う、 など) はこれで既定動作を抑止する。
    ///
    /// 配信はフォーカス中の要素が先で、 [`Self::on_focused_input`] が `true` を
    /// 返した場合はここには来ない (その場合も既定動作は止まる)。 ただし
    /// Tab / Escape はフォーカス操作そのものなので `on_focused_input` を経由せず、
    /// 直接ここに来る。
    ///
    /// 0.4.0 より前はこの戻り値をどこも読んでいなかった。 doc は "Return true if
    /// handled" と言っているのに `true` を返しても既定動作が走る、 という状態
    /// だった (issue #18)。
    ///
    /// ポインタ系イベントの既定動作 (クリック判定・ホバー・管理スクロール) は
    /// 現状これでは止められない。 どのランタイムがどの種別を配るかは
    /// [`input_delivery`] を参照。
    fn on_input(&mut self, _event: &InputEvent) -> bool { false }

    /// Called when a focused text input receives a character/key/IME event.
    /// `id` is the element's `.id()`. Return true if handled.
    /// Default: does nothing. Override to route to your TextInputState.
    fn on_focused_input(&mut self, _id: &str, _event: &InputEvent) -> bool { false }

    /// Element id the app wants to hold focus, if any. Polled once
    /// per frame; the runtime force-sets its `focused_id` to match,
    /// overriding click-driven focus changes. Useful for popups that
    /// open with a known input field and should keep focus until
    /// they're dismissed (Spotlight / command-palette pattern).
    /// Default `None` means "let click-to-focus drive it."
    ///
    /// [`testing::Harness`](crate::testing::Harness) も同じ経路を通るので、
    /// 「クリックせずに打てる」ことをそのままテストできる — `h.frame()` を
    /// 1 回回せば `h.focused_id()` に出る ([#28](https://github.com/Mutafika/sabitori/issues/28))。
    fn desired_focus(&self) -> Option<String> { None }

    /// **1 回だけ**焦点を当てたい要素の id ([#75] の 14)。
    ///
    /// [`Self::desired_focus`] との違いは意味:
    ///
    /// | | 意味 | 使う場面 |
    /// |---|---|---|
    /// | `desired_focus` | 主張し**続ける** (毎フレーム引き戻す) | モーダルから出さない |
    /// | `take_focus_once` | 1 回だけ当てる | 画面を開いたら検索欄へ |
    ///
    /// `&mut self` なので、溜めておいた要求をそのまま取り出せる:
    ///
    /// ```ignore
    /// fn take_focus_once(&mut self) -> Option<String> {
    ///     self.focus_next.take()
    /// }
    /// ```
    ///
    /// 当てたあとユーザーが別の欄を押せば、そのまま移る (引き戻さない)。
    ///
    /// [#75]: https://github.com/Mutafika/sabitori/issues/75
    fn take_focus_once(&mut self) -> Option<String> { None }

    /// The caret rectangle to hand the platform IME, in window-logical pixels
    /// `(x, y, width, height)` — where the conversion / candidate window should
    /// anchor (e.g. Japanese 変換候補). Polled once per frame; the runtime calls
    /// `Window::set_ime_cursor_area` with it (deduped). Without this, winit
    /// leaves the area at the window origin, so the candidate window sits in the
    /// top-left instead of by the text. Default `None` keeps that old behavior.
    /// Return the focused input's caret rect (terminal cursor cell, text field
    /// caret, …); `None` when nothing is being typed into.
    fn ime_cursor_area(&self) -> Option<(f32, f32, f32, f32)> { None }

    /// Whether the platform IME should be active at all. Polled once per
    /// frame (deduped). Return `false` while the app has no text-entry
    /// target — winit then disables IME on the window, which also cancels an
    /// in-flight composition (macOS), so a dialog that closes mid-変換
    /// discards the composition instead of leaving an orphaned candidate
    /// window floating over the app. Default `true` keeps the old always-on
    /// behavior (right for apps like terminals that accept IME input without
    /// a focused field).
    fn ime_allowed(&self) -> bool { true }

    /// Android: 焦点を受ける所のタップで、ソフトキーボードを出すか。`click_count` は
    /// 連続タップの何回目か。そのタップの `on_click` の後に聞く。
    ///
    /// 読むことの多い所 (端末の本体など) で、タップは選ぶだけ、ダブルタップで出す、に
    /// するなら `click_count >= 2` を返す。`false` は「このタップでは出さない」だけで、
    /// 出ているキーボードはそのまま ([`ime_allowed`](Self::ime_allowed) の偽はしまう)。
    /// 既定は `true`。
    ///
    /// iOS では聞かない: キーボードを持つ隠しの欄が外付けキーボードの打鍵も受けるので、
    /// タップで出さないと外付けでも打てなくなる。
    fn tap_raises_keyboard(&self, _click_count: u32) -> bool { true }

    /// Called every frame with delta time. Use for animation ticking.
    fn tick(&mut self, _dt: f32) {}

    /// アプリ自身のアニメーションが動いているか。
    ///
    /// **`tick(dt)` で絵を動かすなら上書きすること。** ランタイムが持つ
    /// アニメーター (スクロール / スタイル / presence / ドラッグ / tooltip) は
    /// ランタイムが自分で見るが、アプリの状態は見えない。既定の
    /// [`lazy_render`](Self::lazy_render) は `true` なので、ここで名乗らないと
    /// **入力が無いあいだ画面が止まる**。
    ///
    /// 一度きりの変化なら [`poll_dirty`](Self::poll_dirty) の方。
    fn is_animating(&self) -> bool { false }

    /// Element ids whose layout position should be reported back in
    /// [`BuildResult::probe_positions`](sabitori_core::build::BuildResult::probe_positions),
    /// **even while they are scrolled out of view**.
    ///
    /// `hit_regions` only carries visible elements — anything fully outside its
    /// parent clip is dropped — so an app cannot ask "where is element X" for
    /// off-screen content. That is precisely what scroll-to-element needs: to
    /// bring row 400 of a long list to the top, you must know where row 400 is
    /// while it is nowhere near the screen. Layout knows; this opts an id into
    /// having that position reported.
    ///
    /// Called once per frame before the tree is built. Return empty (the
    /// default) for zero cost — probing is skipped entirely when the set is empty.
    fn build_probes(&self) -> Vec<String> { Vec::new() }

    /// Return pending programmatic scroll requests for `.scroll(id)` containers.
    /// Drained once per frame after layout. `(id, y)` — pass `f32::MAX` for "bottom".
    /// Return empty to leave scroll untouched (user controls it via wheel).
    fn scroll_intents(&mut self) -> Vec<ScrollIntent> { Vec::new() }

    /// スクロール位置を**次の `view()` の前に**その場で差分ずらす（[`ScrollShift`]）。
    ///
    /// [`Self::scroll_intents`] との違いは 2 つ。
    ///
    /// * **いつ効くか**: intents はレイアウトの後に流れるので、`on_build` で出した
    ///   要求は次のフレームを組み終えるまで効かない。shifts は次のフレームの
    ///   `view()` より前に当たるので、`ctx.scroll_info` にもう反映されている。
    ///   「実測したら上の行が 30px 伸びていた」を `on_build` で知って、次の 1 枚で
    ///   打ち消せる — ずれが画面に出ない。
    /// * **どう動くか**: intents は目標を置き直す（ばねで動き、慣性を止める）。
    ///   shifts は値と目標を同時に平行移動する（ばねも慣性もそのまま続く）。
    ///   ユーザーが上へ弾いている最中に呼んでも、指の勢いを殺さない。
    ///
    /// 毎フレーム 1 回、`view()` の前に汲まれる。既定は空。
    fn scroll_shifts(&mut self) -> Vec<ScrollShift> { Vec::new() }

    /// 今の画面を表す URL の断片 (web のみ)。
    ///
    /// 変わったらランタイムが `history.pushState` する。戻る / 進む と
    /// 再読み込みが効くようになり、詳細画面の URL を人に渡せる。
    /// native では呼ばれるが何も起きない。
    ///
    /// ```ignore
    /// fn url_fragment(&self) -> Option<String> {
    ///     Some(match &self.route {
    ///         Route::List => "#/vehicles".into(),
    ///         Route::Detail(id) => format!("#/vehicle/{id}"),
    ///     })
    /// }
    /// fn on_url_changed(&mut self, fragment: &str) {
    ///     self.route = Route::parse(fragment);
    /// }
    /// ```
    ///
    /// `Route` との対応はアプリが持つ。ランタイムは**文字列を出し入れする
    /// だけ**で、経路の意味には触らない
    /// ([#74](https://github.com/Mutafika/sabitori/issues/74))。
    fn url_fragment(&self) -> Option<String> { None }

    /// 非同期タスクの受け皿を渡す ([#64])。
    ///
    /// ```ignore
    /// struct App { tasks: Tasks<App>, /* … */ }
    /// fn tasks(&self) -> Option<&Tasks<Self>> { Some(&self.tasks) }
    /// ```
    ///
    /// 渡すと、終わったタスクの結果が**毎フレーム自動で当たり、再描画も
    /// 走る**。`poll_dirty` を書く必要は無い。`Harness` からは
    /// [`run_until_idle`](crate::testing::Harness::run_until_idle) で待てる。
    ///
    /// [#64]: https://github.com/Mutafika/sabitori/issues/64
    fn tasks(&self) -> Option<&crate::tasks::Tasks<Self>>
    where
        Self: Sized,
    {
        None
    }

    /// [`files::pick`] の結果。`key` は要求したときに付けた札。
    ///
    /// 「キャンセル」と「この環境では選べない」は
    /// [`PickResult`](crate::files::PickResult) で分かれる — 空の `Vec` に
    /// まとめると、アプリが出すべき案内を決められない。
    ///
    /// [`files::pick`]: crate::files::pick
    fn on_files_picked(&mut self, _key: &str, _result: crate::files::PickResult) {}

    /// [`dialog::ask`](crate::dialog::ask) の答え。`key` は聞いたときに付けた札。
    fn on_dialog_answered(&mut self, _key: &str, _answer: crate::dialog::Answer) {}

    /// [`dialog::ask`](crate::dialog::ask) を OS の確かめの窓で出すか (既定 `true`)。
    /// OS の窓があるのは macOS (`NSAlert`) だけで、他の OS はいつも窓の中に描く。
    /// `false` にすると macOS でも窓の中に描く — 見た目をアプリに揃えたいとき。
    fn native_dialogs(&self) -> bool { true }

    /// 窓の中に描くダイアログ ([`dialog::ask`](crate::dialog::ask)) の見た目。
    /// 既定は `ctx.theme` の色。
    fn ask_dialog_style(&self, ctx: &ViewContext) -> sabitori_widgets::AskDialogStyle {
        sabitori_widgets::AskDialogStyle::from_theme(&ctx.theme)
    }

    /// OS から「閉じたい」と来た。`false` を返すと閉じない (終了なら終わるのをやめる)。
    ///
    /// 来るのは利用者が窓やアプリを閉じようとしたときだけ: 窓の閉じるボタン
    /// (`.window_action(WindowAction::Close)` のボタンも)、macOS の ⌘Q・Dock の
    /// 「終了」・ログアウト ([`CloseReason`])。**キー (⌘W など) はランタイムが持たない** —
    /// アプリが自分で閉じる [`Self::take_close_request`] はここを通らない。
    ///
    /// 断ったあとどうするかはアプリが決める。保存していない変更を確かめるなら、ここで
    /// [`dialog::ask`](crate::dialog::ask) を出して `false` を返し、答えが来たら
    /// [`Self::take_close_request`] で閉じる。
    ///
    /// 終了は窓ごとに聞く。どの窓も `true` なら終わる。断った窓があれば終わるのをやめ、
    /// `true` を返した窓だけ閉じる。
    fn on_close_requested(&mut self, _reason: CloseReason) -> bool { true }

    /// 戻る / 進む、または起動時の URL。[`Self::url_fragment`] の対。
    ///
    /// ランタイムが `pushState` した直後には**呼ばれない** (アプリが既に
    /// その画面に居るので、呼ぶと自分の遷移を自分で解釈し直すことになる)。
    fn on_url_changed(&mut self, _fragment: &str) {}

    /// 主窓を閉じたい。`true` を返すと、OS の閉じるボタン (`CloseRequested`) と同じく
    /// この窓を閉じる — アプリの `Drop` も走る。最後の窓ならアプリが終わる
    /// ([`Self::take_new_windows`])。[`Titlebar::Custom`] の帯に自分で描いた
    /// 閉じるボタン用 (ボタンに `.window_action(WindowAction::Close)` を付けても同じ道を
    /// 通るので、閉じる前に何かするのでなければそちらが早い)。毎周回読むので、返したら
    /// 旗を下ろすこと。
    fn take_close_request(&mut self) -> bool { false }

    /// 同じプロセスで**主窓をもう 1 つ**開く。返したアプリはそれぞれ自分の主窓を持ち、
    /// 入力 (キー・文字・IME・ドラッグ・メニュー・ホバー・スクロール)・描画・別窓・
    /// `Drop` まで、最初の窓と同じに扱われる。ファイラの「新しいウインドウ」のような、
    /// 同じ画面をもう 1 枚開く用。毎周回読むので、返したら空にすること。
    ///
    /// アプリどうしはランタイムがつながない。窓をまたいで分け合う物 (設定・切り取った
    /// 物など) は、アプリが `Rc` などで新しいアプリに持たせて渡す。窓は頼んだ窓から
    /// 少しずらして出る ([`Self::position`] が `Some` ならそちら)。閉じるのは窓ごとで
    /// ([`Self::take_close_request`] / OS の閉じるボタン)、最後の窓が閉じるとアプリが
    /// 終わる。⌘Q (macOS の「終了」) で終わる時も、開いていた窓のアプリの `Drop` が走る。OS から渡されたパス ([`Self::on_open_paths`]) は、最後に焦点を持った窓の
    /// アプリへ届く。
    ///
    /// web は窓を増やせないので読まない。テストでは
    /// [`Harness::take_new_windows`](crate::testing::Harness::take_new_windows) が受け取る。
    fn take_new_windows(&mut self) -> Vec<Self>
    where
        Self: Sized,
    {
        Vec::new()
    }

    /// OS から「このアプリで開いて」と渡されたファイル・フォルダ (macOS: Finder の
    /// 「このアプリで開く」、`open -a`、Dock のアイコンへのドロップ、既定のアプリに
    /// なっている種類のダブルクリック)。起動のきっかけになった分も、起動後に来た分も
    /// ここに届く (起動時の分は最初の窓ができた後)。主窓が複数あるときは、最後に焦点を
    /// 持った窓のアプリへ ([`Self::take_new_windows`])。
    ///
    /// LaunchServices を通る経路なので、`.app` として起動されたときだけ届く。
    /// 受け付ける種類は Info.plist の `CFBundleDocumentTypes` で宣言する。
    fn on_open_paths(&mut self, _paths: Vec<std::path::PathBuf>) {}

    /// 動いている最中に、もう一度開かれた (macOS: Dock のアイコンを押した、Finder・
    /// Launchpad で選んだ、`open -a`)。開かれた回数だけ呼ぶ。届け先は
    /// [`Self::on_open_paths`] と同じ、最後に焦点を持った窓のアプリ。
    ///
    /// `has_visible_windows` はそのとき見えている窓があったか (OS が添えてくる値)。
    /// 何もしなくても見た目は macOS の決まりどおりで、`true` なら前に出すだけ、
    /// `false` (全部しまわれている) なら 1 枚戻す。窓を足すなら、ここで
    /// [`Self::take_new_windows`] に積む — `false` のときに足すと、戻る 1 枚と合わせて
    /// 2 枚出る。
    fn on_reopen(&mut self, _has_visible_windows: bool) {}

    /// Called when a drag completes over a drop zone.
    /// `data` is from `.draggable()`, `target_id` is the drop zone's `.id()`.
    fn on_drop(&mut self, _data: &str, _target_id: &str) {}

    /// Called when a drag exits the window (for OS-level drag).
    ///
    /// macOS では、ここで絵を渡さずに OS のドラッグを始めると
    /// ([`start_file_drag_movable`](crate::macos_drag::start_file_drag_movable) など)、
    /// 窓の中で描いていた [`Self::drag_ghost`] がそのまま OS のドラッグの絵になる —
    /// 窓の外へ出ても、掴んだ絵が変わらない。
    fn on_drag_out(&mut self, _data: &str) {}

    /// Return a ghost element to show while dragging.
    fn drag_ghost(&self, _ctx: &ViewContext) -> Option<Element> { None }

    /// Called when the cursor leaves the window. Useful for drag-out detection.
    fn on_cursor_left(&mut self) {}

    /// Access the window for platform-specific operations (e.g., OS drag).
    fn set_window(&mut self, _window: std::sync::Arc<winit::window::Window>) {}

    /// PNG bytes for the OS window / dock icon. Decoded once at window
    /// creation. Return `None` (default) to let the OS pick. Useful so
    /// `cargo run` shows the app's brand icon instead of the terminal /
    /// generic binary glyph. On macOS this also sets the running dock
    /// icon via `NSApp.setApplicationIconImage` — for shipped `.app`
    /// bundles the bundle's `.icns` still wins, this is a dev nicety.
    fn window_icon(&self) -> Option<Vec<u8>> { None }

    /// Window title. 変われば主窓の題も付け直す (ランタイムが毎周回比べる)。
    fn title(&self) -> &str { "Sabitori" }

    /// Initial window size (logical pixels).
    ///
    /// **iOS では使わない** — 窓は常に画面全体で、中身は [`ViewContext::safe_area`] の内側に
    /// 置く（要求サイズを渡すと winit がそれを画面の枠にしてしまい、大きい機種で黒く抜ける）。
    fn size(&self) -> (f32, f32) { (1000.0, 700.0) }

    /// Optional initial window position in logical pixels (top-left).
    /// `None` lets the OS pick. Useful for panel-style apps that want to
    /// pin themselves to a screen edge.
    fn position(&self) -> Option<(f32, f32)> { None }

    /// Minimum window size (logical pixels). Default 400x300.
    ///
    /// **iOS では使わない** — [`Self::size`] と同じく、窓は常に画面全体。
    fn min_size(&self) -> (f32, f32) { (400.0, 300.0) }

    /// Whether the window background should be transparent.
    fn transparent(&self) -> bool { false }

    /// Optional backdrop-blur material rendered behind the wgpu surface.
    /// Requires `transparent()` returning true to actually be visible.
    /// macOS-only effect — non-macOS targets ignore the value.
    fn backdrop_blur(&self) -> Option<BackdropBlur> { None }

    /// If `Some(h)`, the backdrop blur covers only the top `h` logical pixels
    /// of the window, anchored to the top edge. Useful for panel apps with a
    /// fullscreen window where only the bar zone should be blurred — the
    /// rest stays truly transparent so apps beneath remain visible. `None`
    /// (default) covers the whole window. Ignored when `backdrop_blur`
    /// returns `None`.
    fn backdrop_blur_top_strip_height(&self) -> Option<f32> { None }

    /// Whether to use OS window decorations (title bar, buttons).
    /// Return false for a fully custom title bar.
    fn decorations(&self) -> bool { true }

    /// タイトルバーの形。既定は OS 標準 ([`Titlebar::Native`])。
    ///
    /// [`Titlebar::Unified`] にすると、macOS では Warp・Safari のように
    /// タイトルバーとアプリの帯が 1 段になる。帯の置き方は [`Titlebar::Unified`] を
    /// 参照。[`Titlebar::Custom`] なら信号ボタンも消え、窓の操作ボタンはアプリが描く。
    /// 効くのは macOS の主窓だけ (他の OS・[`ExtraWindow`] は標準のまま)。
    fn titlebar(&self) -> Titlebar { Titlebar::Native }

    /// 窓の縁と角の内側に、大きさを変える持ち手を置く。既定は置かない (`None`)。
    ///
    /// 中身を窓の上端まで広げた窓 ([`Titlebar::Unified`] / [`Titlebar::Custom`]) は、
    /// macOS で縁の外側からつかみにくい (内側の細い所でしか効かない)。持ち手を置くと、
    /// 縁の内側の帯と下の角の内側の四角でカーソルが大きさ変えの矢印になり、押すと
    /// アプリには渡さずに窓の大きさを変える。持ち手の上の部品はホバーも押下も受けない
    /// ので、縁に寄せた部品と重ならない大きさにすること (上の角を広げないのはそのため)。
    /// 効くのは主窓だけで、フルスクリーン中は置かない。詳しくは
    /// [`ResizeHandles`](crate::ResizeHandles)。
    fn resize_handles(&self) -> Option<crate::ResizeHandles> { None }

    /// macOS-only hook, called once with the underlying winit `Window`
    /// right after creation. Use this to set platform-specific properties
    /// winit doesn't expose: `NSWindow.level`, `collectionBehavior`,
    /// `ignoresMouseEvents`, etc. Default is a no-op.
    #[cfg(target_os = "macos")]
    fn macos_configure_window(&self, _window: &Window) {}

    /// Override the generic sans-serif family with a specific face name.
    /// Use e.g. `"Hiragino Sans"` on macOS to keep kanji from routing
    /// through Chinese-styled system fonts. `None` (default) keeps
    /// cosmic-text's generic resolution.
    fn preferred_font_family(&self) -> Option<String> { None }

    /// Override the generic monospace family for *monospace* text (anything
    /// drawn with `.mono()`). Return a face name (e.g. `"Hack"`) to render
    /// fixed-width text in that font instead of the OS default monospace.
    /// Read every frame, so an app can drive it from a font picker and have
    /// the change apply live. `None` (default) keeps the generic resolution.
    fn preferred_monospace_family(&self) -> Option<String> { None }

    /// Fonts to load at startup. Return raw TTF/OTF data.
    /// These are registered before the first frame, so they're available
    /// to cosmic-text for text shaping and measurement.
    ///
    /// ## wasm では
    ///
    /// ブラウザにシステムフォントは無い。 `builtin-font-jp` feature (既定で
    /// 有効) が wasm ビルドに HackGen (白源) を積むので、 **何も返さなくても
    /// 日本語 UI がそのまま出る**。 `builtin-font-latin` に落とすと 302KB まで
    /// 軽くなるが、 日本語は豆腐になる。
    ///
    /// ここで返した分は wasm にそのまま乗る。 大きなフォントは
    /// [`font_assets`](Self::font_assets) で宣言すると、 wasm では起動時に取ってくる。
    ///
    /// ここで返したフォントは組み込みより**先**に当たるので、 上書きの心配は
    /// 要らない。 組み込みは穴埋めにしか使われない。
    ///
    /// **native と wasm で見た目を揃えたいなら、 組み込みに寄りかからず必ず
    /// ここで渡すこと。** 組み込みは wasm にしか積まれないので、 native では
    /// システムフォントが埋めてしまい、 同じソースが環境ごとに違う顔になる。
    ///
    /// ```ignore
    /// fn fonts(&self) -> Vec<Vec<u8>> {
    ///     vec![
    ///         include_bytes!("../assets/fonts/Hack-Regular.ttf").to_vec(),
    ///         include_bytes!("../assets/fonts/Hack-Bold.ttf").to_vec(),
    ///     ]
    /// }
    /// ```
    fn fonts(&self) -> Vec<Vec<u8>> { Vec::new() }

    /// 起動時に読み込むフォントを**宣言だけ**する。 [`fonts`](Self::fonts) の後ろに入る。
    ///
    /// native はビルド時に埋め込み (最初のフレームから効く)、 wasm は起動時に
    /// fetch して届いた順に足す (wasm の大きさに乗らない)。 届くまでの数フレームは
    /// 組み込みか `fonts()` の face で描かれ、 届いたら組み直される。
    ///
    /// ```ignore
    /// fn font_assets(&self) -> Vec<sabitori::fonts::FontAsset> {
    ///     vec![
    ///         sabitori::font_asset!("assets/fonts/NotoSansJP-Regular.otf"),
    ///         sabitori::font_asset!("assets/fonts/Hack-Bold.ttf"),
    ///     ]
    /// }
    /// ```
    ///
    /// 配信側にも同じパスで置くこと (trunk なら
    /// `<link data-trunk rel="copy-dir" href="assets/fonts" data-target-path="assets/fonts" />`)。
    fn font_assets(&self) -> Vec<crate::fonts::FontAsset> { Vec::new() }

    /// Return the app theme. Override to customize colors.
    /// The theme is available in `view()` via `ctx.theme`.
    fn theme(&self) -> sabitori_core::AppTheme { sabitori_core::AppTheme::default() }

    /// 何も変わっていないフレームを描かない (既定 `true`)。
    ///
    /// `false` を返すと、入力もアニメーションも無い idle の窓が
    /// [`target_frame_interval`](Self::target_frame_interval) ごとに
    /// view の構築・レイアウト・GPU の提示を回し続ける。既定の 8ms と
    /// `present_mode: Immediate` の組では **1 コアと GPU の一部を焼き続ける**
    /// ([#53](https://github.com/Mutafika/sabitori/issues/53))。
    ///
    /// `true` のとき、ランタイムが redraw を出すのは次のいずれか:
    ///
    /// - 入力・フォーカス・リサイズ・IME・ドロップ等のイベントが来た
    /// - ランタイム側のアニメーションが動いている
    ///   (スクロールのばね / スタイル / presence / ドラッグ / tooltip の遅延 /
    ///   **登録済みテキスト欄のキャレット点滅**)
    /// - アプリが [`is_animating`](Self::is_animating) で `true` を返した
    /// - アプリが [`poll_dirty`](Self::poll_dirty) で `true` を返した
    ///
    /// **`tick` で自前に絵を動かすなら [`is_animating`](Self::is_animating) を
    /// 上書きすること。** 書かないと画面が止まる — ランタイムにはアプリの状態が
    /// 変わったかどうかを知る手段が無い。
    ///
    /// [`run_scene`](crate::run_scene) の [`SceneApp`](crate::SceneApp) にも
    /// 同じ判定が効く (#55)。 **`render_scene` が自前の時計で絵を動かすなら
    /// 名乗ること** — カメラが回り続ける・粒子が飛ぶといった 3D 側の動きは、
    /// UI 側のイベントも `tick` の状態変化も伴わないので、 名乗らないと
    /// 次のクリックまで scene ごと止まる。
    fn lazy_render(&self) -> bool { true }

    /// 窓が**見えるようになった / 見えなくなった**ときに呼ばれる。
    ///
    /// 最小化と「別の窓に完全に覆われた」の両方で `false` が来る (macOS の
    /// `Occluded`)。ランタイムは見えないあいだ**描画を止める**ので、絵のための
    /// 実装は要らない — ここを上書きするのは、**アプリ側の重い更新を止める**
    /// ためだけ ([#79](https://github.com/Mutafika/sabitori/issues/79))。
    ///
    /// ```ignore
    /// fn on_visibility_changed(&mut self, visible: bool) {
    ///     self.stream.set_paused(!visible);   // 見えない間はサーバから引かない
    /// }
    /// ```
    ///
    /// 見えるようになった側では、ランタイムが**溜まった変化を 1 枚にまとめて
    /// 描き直す**ので、アプリから再描画を要求する必要はない。
    fn on_visibility_changed(&mut self, _visible: bool) {}

    /// 窓が**前に出た / 前から外れた** (キー入力を受ける窓になった / でなくなった)
    /// ときに呼ばれる。Android ではアプリが前に戻った / 裏に回ったとき。
    /// 利用者がこの窓 (この端末) に向き直った合図として使える。
    fn on_window_focus(&mut self, _focused: bool) {}

    /// 毎 tick の最後に問われる。`tick` が絵を変えたなら `true`。
    ///
    /// **一度きりの変化**のための口。連続して動き続けるものは
    /// [`is_animating`](Self::is_animating) の方を上書きする。
    ///
    /// 既定 `false` — 入力で動く UI は書かなくてよい (イベント自体がフレームを
    /// 無効化する)。上書きするのは、`tick` がワーカースレッドのチャンネルを
    /// 汲む・タイマの満了を拾う等、**外から来た変化**を反映するとき。
    fn poll_dirty(&mut self) -> bool { false }

    /// Target tick + redraw cadence. Default 8ms (≈120Hz) so ProMotion
    /// displays run native and 60Hz displays still align cleanly to vsync
    /// (render finishes with headroom before the next 16.67ms slot, no
    /// drift jitter). Override to `Duration::from_millis(16)` if a 60Hz
    /// cap is preferred (lower CPU at the cost of vsync-drift jitter on
    /// 60Hz displays when render runs long).
    fn target_frame_interval(&self) -> std::time::Duration {
        std::time::Duration::from_millis(8)
    }

    /// 画像テクスチャに使ってよい GPU メモリの上限 (既定 256 MiB)。
    ///
    /// 超えた分は最も長く使われていない物から捨てられ、再び描かれたときに
    /// 上げ直される。捨てても絵は欠けない — 描画のたびに元データごと渡されるので。
    ///
    /// 既定で足りるのが普通で、触るのは両極の場合:
    ///
    /// - **上げる**: 大きな画像を何十枚も同時に画面へ出す。予算が 1 フレームぶん
    ///   の working set を下回ると、毎フレーム捨てては上げ直す往復が起きる
    ///   (絵は出るが遅くなる)。
    /// - **下げる**: 組み込みなど GPU メモリが厳しい環境。
    fn texture_budget_bytes(&self) -> usize {
        sabitori_gpu::TextureBudget::DEFAULT_BUDGET_BYTES
    }

    /// Secondary windows the app wants open alongside the primary `view()`
    /// window. Called once at startup. Each entry's `key` identifies the
    /// window for `view_for` / `set_extra_window` / `macos_configure_extra_window`
    /// routing. Default: empty (single-window app, fully backward compatible).
    ///
    /// Each extra gets its own GPU surface and view build. Hover and managed
    /// scroll work inside it the same way as in the primary (see
    /// [`ExtraWindow`]); clicks and unconsumed wheel reach the app through
    /// [`DeclarativeApp::on_extra_input`]. Click-through overlays
    /// (`setIgnoresMouseEvents:YES`), HUDs and per-display panels simply
    /// never receive pointer events.
    fn extra_windows(&self) -> Vec<ExtraWindow> { Vec::new() }

    /// Consume a pending request to rebuild the extra-window set.
    ///
    /// `extra_windows()` is otherwise queried once, when the primary
    /// window comes up. An app whose window layout is derived from
    /// something that changes at runtime — most obviously the set of
    /// connected displays — raises this to have the runtime re-query
    /// the list and move, spawn, or close windows to match.
    ///
    /// Called once per frame, so implementations must return `true`
    /// only once per change (take-and-clear), not for as long as the
    /// condition holds.
    fn take_window_reconcile(&mut self) -> bool { false }

    /// Build the UI for the given extra-window `key`. Default returns an
    /// empty container so apps that declare extras without overriding this
    /// see something obviously wrong (blank window) instead of mysteriously
    /// inheriting `view()`.
    fn view_for(&self, _key: &str, _ctx: &ViewContext) -> Element {
        sabitori_core::div()
    }

    /// macOS post-creation hook for an extra window. Use to set NSWindow
    /// level, `ignoresMouseEvents`, collection behavior — anything winit
    /// doesn't expose. Default no-op.
    #[cfg(target_os = "macos")]
    fn macos_configure_extra_window(&self, _key: &str, _window: &Window) {}

    /// Hand the app the underlying winit `Window` for an extra, mirroring
    /// `set_window` for the primary. Use for platform APIs that need a
    /// window handle (e.g. global event monitor wake-up). Default no-op.
    fn set_extra_window(&mut self, _key: &str, _window: std::sync::Arc<Window>) {}

    /// 別窓でのクリック、管理スクロールが受けなかったホイール、ピンチ、大きさの変化 ([`ExtraInput`])。
    /// キー入力は主窓と同じ道に来るのでここには来ない。ホバーと `.scroll(id)` は
    /// ランタイムが持つので、ここで受けなくても効く。既定は何もしない。
    fn on_extra_input(&mut self, _key: &str, _input: ExtraInput) {}

    /// One-time 3D scene setup for an extra window with `scene_3d = true`.
    /// Mirrors `SceneApp::setup`. Use to create custom pipelines /
    /// buffers / bind groups against the extra's GPU device. Default
    /// no-op (extras with `scene_3d = false` never see this).
    #[cfg(not(target_arch = "wasm32"))]
    fn setup_extra_scene(&mut self, _key: &str, _ctx: &GpuContext) {}

    /// Called when an extra's window resizes. Mirrors
    /// `SceneApp::on_resize` — the depth texture has already been
    /// recreated by the runtime by the time this fires. Default no-op.
    #[cfg(not(target_arch = "wasm32"))]
    fn on_resize_extra_scene(&mut self, _key: &str, _ctx: &GpuContext) {}

    /// Render the 3D scene into an extra window. Same contract as
    /// `SceneApp::render_scene` — the app creates its own render pass
    /// on `ctx.encoder`. Called once per frame, *before* the 2D
    /// `view_for(key)` overlay, and only for extras with
    /// `scene_3d = true`. Default no-op.
    #[cfg(not(target_arch = "wasm32"))]
    fn render_extra_scene(&mut self, _key: &str, _ctx: &mut SceneRenderContext) {}
}

/// このランタイムが [`InputEvent`] の各種別をアプリへどう届けるかの宣言。
///
/// [`Delivery`] の doc にある通り、 sabitori はイベント処理を共有しない 3 つの
/// ランタイムを持つ。 この関数は [`InputEventKind`] に対する**網羅マッチ**なので、
/// 種別が増えるとここがコンパイルエラーになり、 配線の判断を必ず通ることになる。
///
/// 消費側にとっては「このランタイムで何が来るか」の一覧でもある。
/// `sabitori::scene_app::input_delivery` / `sabitori_window::input_delivery` と
/// 見比べると、 ランタイム間の差が分かる。
pub fn input_delivery(kind: InputEventKind) -> Delivery {
    match kind {
        // ポインタ系は内部の hit-test / hover / 押下追跡にも使うが、 生のイベントも
        // そのまま `on_input` に流している。
        InputEventKind::PointerMoved
        | InputEventKind::PointerPressed
        | InputEventKind::PointerReleased
        | InputEventKind::PointerCancelled => Delivery::ToApp,

        // winit の `CursorLeft` は専用コールバックに変換していて、
        // `InputEvent::PointerLeft` は組み立てていない。
        InputEventKind::PointerLeft => {
            Delivery::NotProduced("カーソルの離脱は DeclarativeApp::on_cursor_left で伝える")
        }

        // ホイールは**管理スクロールより先に** `on_input` へ届く。`true` で消費、
        // `false` なら管理コンテナ → `on_scroll_xy` へ落ちる (#58)。
        InputEventKind::Wheel => Delivery::ToApp,

        // IME / キーボードはフォーカス中の要素へ先に渡し、 消費されなければ
        // `on_input` に落とす。
        InputEventKind::ImeEnabled
        | InputEventKind::ImePreedit
        | InputEventKind::ImeCommit
        | InputEventKind::KeyInput
        | InputEventKind::CharInput => Delivery::ToApp,

        InputEventKind::ModifiersChanged => Delivery::ToApp,

        // Cmd/Ctrl+V を捕まえてクリップボードを読み、 1 イベントとして配る。
        InputEventKind::Paste => Delivery::ToApp,
    }
}

/// Per-extra-window resources. Each extra has its own GPU surface and
/// renderer set, the last frame's layout (for hit-testing), and its own
/// pointer state — hover, press, managed scroll ([`ExtraPointer`]).
///
/// [`ExtraPointer`]: crate::extra_pointer::ExtraPointer
struct ExtraWindowState {
    key: String,
    window: Arc<Window>,
    renderer: GpuRenderer,
    text_renderer: TextRenderer,
    image_renderer: sabitori_gpu::ImageRenderer,
    ring_renderer: sabitori_gpu::RingRenderer,
    line_renderer: sabitori_gpu::LineRenderer,
    group_renderer: sabitori_gpu::GroupRenderer,
    fill_renderer: sabitori_gpu::FillRenderer,
    measure_cache: std::cell::RefCell<crate::bridge::MeasureCache>,
    pub(crate) last_build: Option<BuildResult>,
    /// ポインタの位置・ホバー・押下・管理スクロール。窓ごとに別。
    pointer: crate::extra_pointer::ExtraPointer,
    /// 最後に OS へ送ったカーソル (同じものを送り直さない)。
    last_cursor: Option<sabitori_core::Cursor>,
    /// この窓の上で続いているトラックパッドのピンチ (累積倍率)。窓ごとに持つ。
    pinch: Option<crate::input_router::TrackpadPinch>,
    /// `ExtraWindow::resize_handles` の写し (宣言し直すたびに更新)。
    resize_handles: Option<crate::ResizeHandles>,
    /// 縁の持ち手を引っぱっている最中 (macOS。主窓の `window_resize` と同じ)。
    #[cfg(target_os = "macos")]
    resize: Option<crate::window_resize::Drag>,
    /// Mirrors `ExtraWindow::scene_3d` so `redraw_extra` and the
    /// resize handler can branch without re-querying the app's
    /// `extra_windows()` list every frame. (3D の別窓は native だけ。)
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    scene_3d: bool,
    /// 要素の後ろのぼかしの板 (主窓と同じ)。
    #[cfg(target_os = "macos")]
    backdrop_views: crate::macos_blur::BackdropViews,
}

impl ExtraWindowState {
    /// `(x, y)` が窓の縁の持ち手 ([`ExtraWindow::resize_handles`]) のどれに当たるか。
    /// 頼まれていない・フルスクリーン中・帯を掴んでいる間 (掴んだまま縁を横切る) は `None`。
    fn resize_edge_at(&self, x: f32, y: f32) -> Option<crate::ResizeEdge> {
        let handles = self.resize_handles?;
        if self.pointer.holding_bar() || self.window.fullscreen().is_some() {
            return None;
        }
        let size = self.window.inner_size().to_logical::<f32>(self.window.scale_factor());
        crate::window_resize::edge_at(handles, x, y, size.width, size.height)
    }
}

/// Every renderer a window needs, built in one place.
///
/// The native window, the wasm canvas and each extra window all used to
/// assemble this list inline, and the copies had drifted: the wasm one never
/// created a `LineRenderer` (so `polyline()` silently drew nothing on the web)
/// or applied `preferred_font_family`, and the extra-window one ignored the
/// app's fonts entirely (#66). Nothing here is optional per platform, so
/// adding a renderer to this function reaches every window at once.
struct Renderers {
    text: TextRenderer,
    image: sabitori_gpu::ImageRenderer,
    rings: RingRenderer,
    lines: sabitori_gpu::LineRenderer,
    groups: sabitori_gpu::GroupRenderer,
    fills: sabitori_gpu::FillRenderer,
}

fn init_renderers<A: DeclarativeApp>(app: &A, gpu: &GpuRenderer) -> Renderers {
    let format = gpu.surface_config.format;
    let layout = &gpu.globals_bind_group_layout;

    let mut text = TextRenderer::new(&gpu.device, format, layout);
    let user_fonts = crate::fonts::startup_fonts(app);
    if !user_fonts.is_empty() {
        text.prefer_user_fonts(&user_fonts);
    }
    text.set_preferred_family(app.preferred_font_family());
    text.set_preferred_monospace_family(app.preferred_monospace_family());

    let mut image = sabitori_gpu::ImageRenderer::new(&gpu.device, format, layout);
    image.set_texture_budget_bytes(app.texture_budget_bytes());

    Renderers {
        text,
        image,
        rings: RingRenderer::new(&gpu.device, format, layout),
        lines: sabitori_gpu::LineRenderer::new(&gpu.device, format, layout),
        groups: sabitori_gpu::GroupRenderer::new(&gpu.device, format, layout),
        fills: sabitori_gpu::FillRenderer::new(&gpu.device, format, layout),
    }
}

pub(crate) struct AppState<A: DeclarativeApp> {
    pub(crate) app: A,
    /// True when the next frame would visually differ from the last drawn
    /// one. Set on input events / animation activity / app-reported state
    /// changes; cleared after each render. Only consulted when the app
    /// opts into `DeclarativeApp::lazy_render` — otherwise the runtime
    /// redraws unconditionally at 60fps.
    dirty: bool,
    window: Option<Arc<Window>>,
    /// 主窓に今出している題。`title()` と食い違ったら付け直す ([`Self::sync_title`])。
    #[cfg(not(target_arch = "wasm32"))]
    window_title: String,
    /// テスト用: `ctx.safe_area` を窓から読まずにこの値にする（`Harness::set_safe_area`）。
    pub(crate) safe_area_override: Option<sabitori_core::Edges<f32>>,
    /// テスト用: `ctx.window_state` を窓から読まずにこの値にする（`Harness::set_window_state`）。
    pub(crate) window_state_override: Option<WindowState>,
    renderer: Option<GpuRenderer>,
    text_renderer: Option<TextRenderer>,
    image_renderer: Option<sabitori_gpu::ImageRenderer>,
    ring_renderer: Option<sabitori_gpu::RingRenderer>,
    line_renderer: Option<sabitori_gpu::LineRenderer>,
    group_renderer: Option<sabitori_gpu::GroupRenderer>,
    fill_renderer: Option<sabitori_gpu::FillRenderer>,
    /// Shared so a frame's measurer can borrow it while `&mut self` is also
    /// live — `build_frame` takes the measurer as a parameter, and a plain
    /// `&self.measure_cache` inside it would collide with that `&mut self`.
    /// An `Rc` handle cloned by the caller sidesteps the conflict without
    /// copying the cache.
    measure_cache: std::rc::Rc<std::cell::RefCell<crate::bridge::MeasureCache>>,
    last_frame: Instant,
    pub(crate) last_build: Option<BuildResult>,
    /// 最後に描いたドラッグのゴーストだけを組んだ物と、組んだときのカーソル。窓の外へ
    /// 持ち出すときに、これを画像にして OS のドラッグの絵にする (要素は複製できないので、
    /// 描く物とは別に組んで取っておく)。
    #[cfg(target_os = "macos")]
    ghost_build: Option<(BuildResult, f32, f32)>,
    /// 要素の後ろのぼかし ([`sabitori_core::Element::backdrop_blur`]) の板。
    #[cfg(target_os = "macos")]
    backdrop_views: crate::macos_blur::BackdropViews,
    pub(crate) mouse_x: f32,
    pub(crate) mouse_y: f32,
    /// [`DeclarativeApp::take_focus_once`] から汲んだ「1 回だけ」の焦点要求。
    /// 次に焦点を解決するときに 1 度だけ当てて消える (#75 の 14)。
    pending_focus_once: Option<String>,
    /// `focused_id` と同じく Harness から読めるようにしてある (#49)。
    pub(crate) hovered_id: Option<String>,
    /// 現在押されている要素の id。`active_style` (= `.active()` / `.pressable()`)
    /// を畳むのに使う。押下で入り、解放・キャンセル・ウィンドウ外への離脱で消える。
    /// hover と同じく「id を 1 つ持つ」だけの単純な状態で、押したまま外へ払っても
    /// 解放まで押下表示は続く（CSS の `:active` と同じ）。
    pressed_id: Option<String>,
    /// Last cursor we asked winit to display. Used to dedup
    /// `set_cursor` calls — flipping the cursor every frame is cheap
    /// but not free, and Apple's NSCursor swap can show up as a
    /// visual flicker when called every move event.
    last_cursor: Option<sabitori_core::Cursor>,
    /// Last IME caret rect we handed winit (`set_ime_cursor_area`), to dedup —
    /// it's polled every frame but only changes as the caret moves. See
    /// [`DeclarativeApp::ime_cursor_area`].
    last_ime_area: Option<(f32, f32, f32, f32)>,
    /// Last IME-allowed state handed winit (`set_ime_allowed`), to dedup.
    /// See [`DeclarativeApp::ime_allowed`].
    last_ime_allowed: bool,
    pub(crate) focused_id: Option<String>,
    /// 「打った文字がどこにも行かなかった」警告を出したテキスト欄の id。
    /// 毎フレーム鳴らすとログが埋まるので 1 度だけにする。
    /// [`AppState::warn_if_typing_went_nowhere`] を参照。
    warned_unrouted_input: std::collections::HashSet<String>,
    /// `view()` の中でウィジェットが登録した「面倒を見るもの」。 毎フレーム
    /// 差し替わる。 [`AppState::adopt_managed`] を参照。
    managed: Vec<(String, std::rc::Rc<dyn sabitori_core::Managed>)>,
    /// `Element::click` が登録したクリック処理。 毎フレーム差し替わる。
    actions: Vec<(String, sabitori_core::Action)>,
    modifiers: Modifiers,
    last_viewport_w: f32,
    last_viewport_h: f32,
    /// Which modality owns the primary-pointer flow. Blocks the other.
    primary_input: PrimaryInput,
    /// All active touch positions keyed by winit touch id. Used for gesture
    /// recognition (pinch) and active-count tracking.
    active_touches: std::collections::HashMap<u64, (f32, f32)>,
    /// Drag/scroll state of the primary (first) touch. Extra fingers still emit
    /// `InputEvent::Pointer*` but don't steer this flow.
    touch_drag: Option<TouchDrag>,
    /// 外から持ち込まれているファイルのドラッグ (`HoveredFile` から、落とされるか外れるまで)。
    pub(crate) file_drag: Option<FileDrag>,
    /// 選択の両端につまみを描くか。指で選んだ選択だけ (#108)。マウスで選んだ
    /// ときは描かない。
    selection_handles: bool,
    /// 選択が変わったので、もう 1 枚描く (#107)。
    selection_redraw: bool,
    /// 選べる文字の上で押したので、離すまで待っているクリック
    /// `(id, 回数, 押した位置)` (#111)。
    deferred_click: Option<(String, u32, (f32, f32))>,
    /// 窓のつかみどころ (`.window_drag()`) を押して頼まれた窓の操作。押下の処理の
    /// 直後に窓へ渡して空にする (ドラッグは押下を処理しているその場でないと始まらない)。
    /// テストでは [`crate::testing::Harness::take_window_gesture`] が読む。
    pub(crate) window_gesture: Option<WindowGesture>,
    /// 窓の操作 (`.window_action(..)`) を押して頼まれたもの。本物の窓ではその場で
    /// 窓に掛けるので残らない。窓の無い Harness ではここに残り、
    /// [`crate::testing::Harness::take_window_action`] が読む。
    pub(crate) window_action: Option<WindowAction>,
    /// 窓の縁の持ち手を引っぱっている最中 (macOS。押した時の枠とカーソルの位置)。
    #[cfg(target_os = "macos")]
    window_resize: Option<crate::window_resize::Drag>,
    /// Active 2-finger pinch, if any.
    pinch: Option<PinchGesture>,
    /// トラックパッドのピンチ (`WindowEvent::PinchGesture`) の累積倍率。
    /// タッチ由来の [`PinchGesture`] とは出どころが別なので分けて持つ。
    trackpad_pinch: Option<TrackpadPinch>,
    /// `PointerPressed::click_count` の合成 (マウス・タッチ共通)。
    clicks: sabitori_input::ClickCounter,
    /// 直近に `on_click` を配った id (空白は `""`)。`on_double_click` は
    /// 「偶数回目 **かつ** 前回と同じ対象」で鳴らす。
    last_click_id: Option<String>,
    /// トラックパッドの 1 ジェスチャの間、ホイールの届け先を固定する。
    wheel_latch: crate::scroll_sync::WheelLatch,
    /// Managed scroll states, keyed by the id given to `.scroll(id)`.
    pub(crate) scroll_states: std::collections::HashMap<String, sabitori_widgets::ScrollView>,
    /// 掴めるスクロールバー（`.scrollbar_grab`）。判断は
    /// [`crate::runtime_shared::Bars`] が持つ ── scene_app と同じ1つ。
    pub(crate) bars: crate::runtime_shared::Bars,
    /// Managed tooltip hover-delay state.
    tooltip_state: sabitori_widgets::TooltipState,
    /// 窓の中に描く確かめのダイアログ ([`crate::dialog::ask`])。
    /// Harness からも読めるようにしてある。
    pub(crate) ask_dialog: sabitori_widgets::AskDialogState,
    /// Managed drag & drop state.
    /// Harness からも状態を読めるようにしてある (#48)。
    pub(crate) drag_manager: sabitori_widgets::DragManager,
    /// Animated style transitions (hover spring animations).
    style_animator: sabitori_widgets::StyleAnimator,
    /// Presence (mount/unmount) animator.
    presence_animator: sabitori_widgets::PresenceAnimator,
    /// Shared image cache backing `ViewContext::image_url`. Populated in
    /// the background by async fetch + decode tasks.
    image_cache: std::sync::Arc<std::sync::Mutex<sabitori_core::image_cache::ImageCache>>,
    /// Fetch results queued by background tasks, drained into the cache
    /// each frame so `view()` sees ready images synchronously.
    image_pending: std::sync::Arc<std::sync::Mutex<Vec<(String, sabitori_core::image_cache::CacheState)>>>,
    /// Pre-built `ImageCtx` handed to each frame's `ViewContext`.
    image_ctx: sabitori_core::ImageCtx,
    /// Set after a render whose glyph atlas overflowed (dropped glyphs). Forces
    /// `must_draw` on the next tick so `maybe_recover_atlas` runs a flush +
    /// re-shape — without it, `lazy_render` parks on the broken frame and the
    /// missing glyphs persist until the user interacts. Cleared each render by
    /// re-reading the atlas state.
    atlas_recover_pending: bool,
    /// このフレームで測れたスクロール枠の大きさが、`view()` の見た値と食い
    /// 違った (#99)。次の tick で `must_draw` を立て、正しい大きさで組み直す。
    /// `dirty` と違い描き終わっても下ろさない (組むたびに測り直して決める)。
    pub(crate) relayout_pending: bool,
    /// 食い違いで続けて描き直した回数。[`crate::scroll_sync::MAX_RELAYOUT_STREAK`] で止める。
    relayout_streak: u8,
    /// 携帯: 前の周回に描くものが無く、ループを寝かせている ([`MOBILE_IDLE_POLL`])。
    #[cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]
    parked: bool,
    /// 携帯のソフトキーボードを出す・しまうの判断 (今は iOS が使う)。入力の
    /// 直後に焦点が文字の欄へ移ったら出す、など ([`crate::keyboard_gate`])。
    keyboard_gate: crate::keyboard_gate::KeyboardGate,
    /// 親からはみ出した子を debug ビルドで知らせる (#95)。
    overflow_debug: crate::overflow_debug::OverflowDebug,
    /// 何も起きない書き間違い (`.click` の型違い・id の重複) を debug ビルドで知らせる。
    mistakes: crate::mistakes::MistakeLog,
    /// 実行時に積まれたフォントのうち、この窓が組版へ入れた本数 (#75 の 13)。
    fonts_applied: usize,
    /// 窓が見えていない (最小化 / 完全に覆われている)。`WindowEvent::Occluded`
    /// で立つ (#79)。
    occluded: bool,
    /// `SABITORI_SCREENSHOT` で 1 枚撮って終わる (#69)。env が無ければ何もしない。
    #[cfg(not(target_arch = "wasm32"))]
    shooter: crate::screenshot::Shooter,
    /// 支援技術へのツリー送出 (#25)。窓を作るときに一緒に作る。
    /// **スクリーンリーダが起きていないあいだは何もしない** — 変換ごと
    /// 省かれるので、ふつうの起動で費用はほぼゼロ。
    #[cfg(not(target_arch = "wasm32"))]
    a11y: Option<crate::a11y::Bridge>,
    /// Secondary windows declared via `DeclarativeApp::extra_windows`.
    /// Keyed by winit `WindowId` so `window_event` can dispatch in O(1).
    /// Empty for single-window apps — zero overhead by default.
    extras: std::collections::HashMap<WindowId, ExtraWindowState>,
    /// 直近フレームの text 要素の hit-test layout。 `render_list_to_gpu_with_hits`
    /// が描画時に出力する。 mouse 座標 → (text_idx, byte) 解決 / selection 描画 /
    /// clipboard 抽出で使う。 frame 単位で全置換 (= 古い frame の layout は捨てる)。
    text_layouts: Vec<crate::bridge::TextHitLayout>,
    /// 現在の文字選択 state (None = 未選択)。 anchor は drag 開始位置、 head は
    /// 現在のドラッグ位置。 Cmd+C / 描画時に anchor〜head の範囲を解釈する。
    selection: Option<TextSelection>,
    /// drag-selection 中か。 mouse_down で text 要素にヒットしたら true、
    /// mouse_up で false。 true の間の mouse_move は selection.head を更新する。
    selecting: bool,
    /// マウスで押したテキスト欄。離すまでの移動で欄の中の選択を伸ばす。
    field_drag: Option<FieldDrag>,
    /// アプリに最後に渡した選択範囲 (#107)。`ctx.text_selection()` の中身で、
    /// 変わったときだけ `on_selection_changed` を呼ぶための比較にも使う。
    pub(crate) selection_snapshot: Option<sabitori_core::SelectedText>,
    /// Last [`UiCapture`] snapshot pushed to the app. Used to dedup
    /// `on_ui_capture` calls to actual state transitions.
    pub(crate) last_capture: UiCapture,
    /// この窓を閉じる (OS の閉じるボタン・`take_close_request`・別窓の閉じる)。
    /// 終わらせるのは持ち主 ([`Host`] / web の handler) — 窓が他にも残っていれば
    /// この窓だけ落とす。
    pub(crate) closed: bool,
    /// 窓を作る場所 ([`Host`] が、頼んだ窓から少しずらして置く)。アプリの
    /// `position()` があればそちら。
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) position_hint: Option<winit::dpi::Position>,
    /// 主窓に 3D シーンを描く口 ([`crate::run_scene`] のときだけ `Some`)。シーンの
    /// アプリも入力・部品・組み立ては宣言的ランタイムと同じ道を通り、違うのは描く段
    /// (`render_scene_then_frame`) と、作るとき・大きさが変わったとき・生のマウスの
    /// 動きだけ。前は `scene_app.rs` に手で写したランタイムが別にあり、ずれていた。
    pub(crate) scene: Option<std::rc::Rc<dyn crate::scene_app::SceneDriver<A>>>,
}

/// 文字選択 state。 `(text_idx, byte_offset)` のペアを anchor / head で持つ。
/// 「正規化されてない」 順序: head の方が anchor より前に来ることもある。
/// 選択範囲を扱う側 (描画 / clipboard) は `range_normalized()` で並べ替えてから
/// 使う。
#[derive(Clone, Debug)]
pub(crate) struct TextSelection {
    /// drag 開始時の (text_idx, byte_offset)。
    pub(crate) anchor: (usize, usize),
    /// 現在の drag head の (text_idx, byte_offset)。
    pub(crate) head: (usize, usize),
    /// anchor 確定時点での anchor.0 が指す text 要素の content snapshot。
    /// view 切替 (list → article 等) で同じ text_idx が違うテキストを指すように
    /// なった時に selection を invalidate するために使う。
    pub(crate) anchor_content: std::sync::Arc<str>,
    /// head が動いた時に最新化される head.0 の content snapshot。
    /// drag 中はリアルタイム更新、 mouse_up 後は最後の値で固定。
    pub(crate) head_content: std::sync::Arc<str>,
}

impl TextSelection {
    /// `(start, end)` を (text_idx, byte) の lexicographic 順で返す。
    pub(crate) fn range_normalized(&self) -> ((usize, usize), (usize, usize)) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    /// 1 文字も選択されていない (anchor == head) ならば true。
    pub(crate) fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// 外 (Finder など) から持ち込まれているファイルのドラッグ。
#[derive(Default)]
pub(crate) struct FileDrag {
    /// 窓の中のカーソル (論理 px)。winit はドラッグ中に `CursorMoved` を送らないので、
    /// macOS は OS に聞いて毎周回取り直す。分からなければ `None` (落とし先も無し)。
    pub(crate) pos: Option<(f32, f32)>,
    /// 届いた `DroppedFile`。winit は 1 ファイルずつ送るので溜め、周回の終わりにまとめて渡す。
    pub(crate) dropped: Vec<std::path::PathBuf>,
}

impl<A: DeclarativeApp> AppState<A> {
    /// 外からのファイルが窓の上に来た (winit は 1 ファイルずつ送る)。
    pub(crate) fn file_hovered(&mut self, path: std::path::PathBuf) {
        if self.file_drag.is_none() {
            self.file_drag = Some(FileDrag::default());
            self.poll_file_drag_pos();
        }
        self.app.on_file_hover(path);
        self.dirty = true;
    }

    /// 外からのファイルが落とされた (1 ファイルずつ)。位置は落とした瞬間のものを使う。
    pub(crate) fn file_dropped(&mut self, path: std::path::PathBuf) {
        let first = self.file_drag.as_ref().is_none_or(|d| d.dropped.is_empty());
        if first {
            self.file_drag.get_or_insert_with(FileDrag::default);
            self.poll_file_drag_pos();
        }
        if let Some(d) = self.file_drag.as_mut() {
            d.dropped.push(path);
        }
    }

    /// 外からのファイルが窓から出た (落とされずに)。
    pub(crate) fn file_hover_cancelled(&mut self) {
        // 落とされた分が渡る前なら、それは残す (渡すのは周回の終わり)
        if self.file_drag.as_ref().is_some_and(|d| d.dropped.is_empty()) {
            self.file_drag = None;
        }
        self.app.on_file_hover_cancelled();
        self.dirty = true;
    }

    /// 溜まった `DroppedFile` を、落とした所の drop zone と一緒にアプリへ (1 回の
    /// ドロップ分まとめて)。渡したら `true`。
    pub(crate) fn flush_file_drop(&mut self) -> bool {
        if self.file_drag.as_ref().is_none_or(|d| d.dropped.is_empty()) {
            return false;
        }
        let target = self.file_drag_zone();
        let paths = self.file_drag.take().map(|d| d.dropped).unwrap_or_default();
        self.app.on_file_drop_at(paths, target.as_deref());
        self.dirty = true;
        true
    }

    /// ドラッグ中のカーソルを OS に聞き直す (macOS)。下の drop zone が変われば描き直す
    /// (入れ先の光を動かす)。
    fn poll_file_drag_pos(&mut self) {
        #[cfg(target_os = "macos")]
        {
            let Some(w) = self.window.as_ref() else { return };
            if self.file_drag.is_none() {
                return;
            }
            let pos = crate::macos_drag::get_mouse_position(w);
            let before = self.file_drag_zone();
            if let Some(d) = self.file_drag.as_mut() {
                d.pos = pos;
            }
            if self.file_drag_zone() != before {
                self.dirty = true;
            }
        }
    }

    /// 外からのドラッグのカーソルの下にある drop zone。
    fn file_drag_zone(&self) -> Option<String> {
        let (x, y) = self.file_drag.as_ref()?.pos?;
        let pt = sabitori_core::Point::new(x, y);
        self.last_build
            .as_ref()?
            .hit_regions
            .iter()
            .find(|r| r.drop_zone && r.rect.contains(pt))
            .and_then(|r| r.id.clone())
    }

    /// `title()` が主窓の題と食い違っていたら付け直す。
    ///
    /// 題は窓を作る時にしか渡していなかったので、開いている物の名前を題に出すアプリ
    /// (ファイラ・エディタ) で、ミッションコントロールや Dock の窓一覧が起動時の題の
    /// ままだった。比べるのは文字列 1 本なので毎周回でよい。
    #[cfg(not(target_arch = "wasm32"))]
    fn sync_title(&mut self) {
        let Some(w) = self.window.as_ref() else { return };
        let title = self.app.title();
        if title != self.window_title {
            w.set_title(title);
            self.window_title = title.to_string();
        }
    }

    /// この窓の物か (主窓か、その別窓)。
    #[cfg(not(target_arch = "wasm32"))]
    fn owns(&self, id: WindowId) -> bool {
        self.window.as_ref().is_some_and(|w| w.id() == id) || self.extras.contains_key(&id)
    }
}

/// 携帯で、描くものが無いときに `poll_dirty` を見回る間隔 (起こされなかった変化を拾う)。
#[cfg(any(target_os = "ios", target_os = "android"))]
const MOBILE_IDLE_POLL: std::time::Duration = std::time::Duration::from_millis(250);

/// iOS の裏にいるあいだ、この周回を休むか (休む周回は**時刻を予約しない**)。
///
/// winit の iOS の予約は、間隔 0.1µs の繰り返しタイマーの次の時刻を動かす作り。
/// 予約したままアプリが OS に止められると、戻った瞬間に CoreFoundation が、止まって
/// いた時間を 0.1µs ずつ足して数え直す。その間メインスレッドは動かない — iPad
/// (M1) で、止まっていた 10 分につき約 2 秒。mearie は 1.8 時間ぶりに戻したとき、
/// 画面を出す制限の 10 秒を超えて終了させられた (0x8BADF00D, 2026-12-01)。
///
/// 回すのは、裏に回った直後の 1 周 (`parked` が下りている) と、`wake` で起こされた
/// ときだけ。ほかの理由で起きた周回まで回すと、iPad では周回のすぐ後に毎回起こされる
/// ので、止められるまで回り続ける。
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
fn nap_in_background(parked: bool, woken: bool) -> bool {
    parked && !woken
}

impl<A: DeclarativeApp> ApplicationHandler for AppState<A> {
    /// ホットリロードのパッチが当たったとき、`run_declarative` が張った
    /// `EventLoopProxy` から届く。ループは待機中 `ControlFlow::Wait` で寝ている
    /// ことがあり、自力ではコードが変わったことに気付けないので、外から起こして
    /// 全ウィンドウを描き直させる。OS から渡されたパスもこの道で起こすが、
    /// 届け先の窓を選ぶのは [`Host`]。
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: ()) {
        // `sabitori::wake` から: 描くかどうかは、この後の周回が `poll_dirty` を
        // たずねて決める。
        if crate::wake::pending() {
            return;
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
        for extra in self.extras.values() {
            extra.window.request_redraw();
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            // Android: 裏から戻った。描画面は新しいものに替わっている。
            #[cfg(target_os = "android")]
            self.resume_surface();
            return;
        }
        let mut attrs = WindowAttributes::default().with_title(self.app.title());
        self.window_title = self.app.title().to_string();
        // iOS は `size()` / `min_size()` を渡さない。winit は iOS で要求サイズを**そのまま
        // 画面の枠**に使うので、渡すと機種に関係なく要求した大きさに固定され、大きい画面では
        // 右と下が黒く抜ける（iPhone 17 Pro Max で 390×844 の枠に描かれていた）。渡さなければ
        // 画面全体になり、回転も `Resized` で追う。システム UI の下は `ctx.safe_area` で避ける。
        #[cfg(not(target_os = "ios"))]
        {
            let (w, h) = self.app.size();
            let (mw, mh) = self.app.min_size();
            attrs = attrs
                .with_inner_size(winit::dpi::LogicalSize::new(w, h))
                .with_min_inner_size(winit::dpi::LogicalSize::new(mw, mh));
        }
        if let Some((x, y)) = self.app.position() {
            attrs = attrs.with_position(winit::dpi::LogicalPosition::new(x, y));
        } else if let Some(p) = self.position_hint {
            attrs = attrs.with_position(p);
        }
        if self.app.transparent() {
            attrs = attrs.with_transparent(true);
        }
        if !self.app.decorations() {
            attrs = attrs.with_decorations(false);
        }
        // macOS: 非アクティブ窓の**初回クリックを content に渡す**。 winit 既定は
        // false で、 他窓（Finder / ブラウザ等）から戻った 1 クリック目が「窓を前面に
        // 出すだけ」で吸われる。 ダッシュボード系は他アプリと行き来しながら操作するので、
        // これが無いと「ボタンを押しても効かない（実は毎回 1 クリック目が死ぬ）」に見える。
        #[cfg(target_os = "macos")]
        {
            use winit::platform::macos::WindowAttributesExtMacOS;
            attrs = attrs.with_accepts_first_mouse(true);
            // 中身と一体のタイトルバー: 帯を透かし、文字を消し、中身を窓の上端まで
            // 広げる。信号ボタンの縦位置は窓を作った後で合わせる (`titlebar::install`)。
            if self.app.titlebar().unified_height().is_some() {
                attrs = attrs
                    .with_titlebar_transparent(true)
                    .with_title_hidden(true)
                    .with_fullsize_content_view(true);
            }
        }
        attrs = sabitori_window::background::apply_background_attrs(attrs);
        // **表示する前に**支援技術のアダプタを作る必要がある (accesskit の要件で、
        // 表示済みの窓に付けようとすると panic する)。そのため窓は必ず非表示で
        // 作り、アダプタを付けてから出す。バックグラウンド起動の隠し窓も同じ道を
        // 通る (向こうは `finish_background_window` が画面外へ運んでから出す)。
        let was_visible = attrs.visible;
        attrs = attrs.with_visible(false);
        let window = Arc::new(event_loop.create_window(attrs).unwrap());
        self.a11y = Some(crate::a11y::Bridge::new(event_loop, &window));
        if was_visible {
            window.set_visible(true);
        }
        sabitori_window::background::finish_background_window(&window);

        // Platform-specific post-creation configuration. winit doesn't
        // expose macOS panel levels, collection behavior, mouse passthrough
        // etc., so we hand the consumer the raw window for those.
        #[cfg(target_os = "macos")]
        {
            // Attach NSVisualEffectView before the consumer hook runs, so
            // anything they set on the window (level, collection behavior)
            // isn't disturbed by our subview surgery.
            if let Some(blur) = self.app.backdrop_blur() {
                crate::macos_blur::attach_backdrop_blur(
                    &window,
                    blur,
                    self.app.backdrop_blur_top_strip_height(),
                );
            }
            crate::titlebar::install(&window, self.app.titlebar());
            self.app.macos_configure_window(&window);
        }

        // App icon. winit's set_window_icon covers Linux/Windows; macOS
        // gets its dock icon via NSApp.setApplicationIconImage (winit
        // is a no-op for the dock there).
        if let Some(png) = self.app.window_icon() {
            apply_window_icon(&window, &png);
        }

        // Enable IME so Japanese (and other) input methods receive preedit/commit events.
        // On iOS `set_ime_allowed` shows/hides the software keyboard, so there it is
        // toggled per focus in the redraw loop instead of forced on at startup.
        // Android も同じ: 起動と同時にキーボードがせり上がってしまう。
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        crate::runtime_shared::enable_ime(&window);
        #[allow(unused_mut)]
        let mut gpu = GpuRenderer::new_with_alpha(window.clone(), self.app.transparent());
        // 3D シーン (`run_scene`): 深度を用意してからアプリにパイプラインを作らせる。
        // 生の相対マウスモーションも受ける (中 / 右ボタンのドラッグ中もカメラが止まらない
        // ように — macOS はその間 `CursorMoved` の位置を更新しない)。
        if let Some(scene) = self.scene.clone() {
            gpu.create_depth_texture();
            scene.setup(&mut self.app, &gpu.gpu_context());
            event_loop.listen_device_events(winit::event_loop::DeviceEvents::Always);
        }
        let r = init_renderers(&self.app, &gpu);
        self.app.set_window(window.clone());
        self.window = Some(window);
        self.renderer = Some(gpu);
        self.text_renderer = Some(r.text);
        self.image_renderer = Some(r.image);
        self.ring_renderer = Some(r.rings);
        self.line_renderer = Some(r.lines);
        self.group_renderer = Some(r.groups);
        self.fill_renderer = Some(r.fills);

        // After the primary is up, create any declared extras. Done
        // here (rather than in a separate event-loop callback) so the
        // first frame of every window is rendered together.
        let extras = self.app.extra_windows();
        for spec in extras {
            self.spawn_extra(event_loop, spec);
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        // On WASM, window + renderer init is handled externally (async).
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // Dispatch events for extra windows first. v1 extras are
        // render-only — only resize / redraw / close are meaningful;
        // input events are dropped (the window is expected to be
        // click-through via macos_configure_extra_window). When the
        // event belongs to an extra we always return early so the
        // primary-window path below never sees foreign WindowIds.
        if self.extras.contains_key(&id) {
            self.handle_extra_event(event_loop, id, event);
            return;
        }
        // 支援技術のアダプタにも見せる (窓の移動・大きさ・焦点を追うため)。
        // **アプリが処理する前に**渡すこと — accesskit_winit の要件。
        #[cfg(not(target_arch = "wasm32"))]
        if let (Some(a11y), Some(window)) = (self.a11y.as_mut(), self.window.as_ref()) {
            a11y.process_event(window, &event);
        }
        // Any event other than the redraw itself counts as a frame
        // invalidation: input, focus, resize, IME, drop, etc. all change
        // either layout or hit-testing in ways that should re-render.
        // We deliberately set this even in non-lazy mode — the flag is
        // free when nobody reads it, and keeping the bookkeeping uniform
        // means the lazy path doesn't drift over time.
        if !matches!(event, WindowEvent::RedrawRequested) {
            self.dirty = true;
        }
        // Android: 打鍵より先に起きたことを先に配る (確定した文字のすぐ後の Enter が、
        // 文字を追い越さないように)。修飾キーは winit が知らせないので、Java 側が
        // その打鍵に付けて知らせたもの (`android_keyboard::key_meta`)。
        #[cfg(target_os = "android")]
        if let WindowEvent::KeyboardInput { event: key, .. } = &event {
            self.poll_android_pointer();
            #[cfg(feature = "android-game-activity")]
            self.poll_android_keyboard();
            let pressed = key.state == winit::event::ElementState::Pressed;
            if let Some(mods) = crate::android_keyboard::take_key_meta(pressed)
                && mods != self.modifiers
            {
                self.set_modifiers(mods);
            }
        }
        match event {
            WindowEvent::CloseRequested => {
                self.request_close(CloseReason::Window);
            }
            // 最小化 / 完全に覆われた (#79)。**描くのを止めるだけ**で、溜まった
            // `dirty` は消さない — 見えた瞬間に 1 枚描き直して追いつく。
            WindowEvent::Focused(focused) => self.window_focus_changed(focused),
            WindowEvent::Occluded(occluded) => {
                if self.occluded != occluded {
                    self.occluded = occluded;
                    self.app.on_visibility_changed(!occluded);
                    // iOS: 裏に回った直後の 1 周は、寝ていても必ず回す
                    // (止められる前に、アプリが最後の変化を汲めるように)。
                    self.parked = false;
                    if !occluded {
                        // 隠れているあいだの変化をまとめてここで出す。
                        self.dirty = true;
                        if let Some(w) = self.window.as_ref() {
                            w.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::Resized(size) => {
                if let (Some(w), Some(r)) = (self.window.as_ref(), self.renderer.as_mut()) {
                    let size = sabitori_window::surface_size(w, size);
                    r.resize(size.width, size.height, w.scale_factor());
                    // 深度はレンダラが作り直してある。シーンの描き先を合わせさせる。
                    if let Some(scene) = self.scene.as_ref() {
                        scene.on_resize(&mut self.app, &r.gpu_context());
                    }
                    w.request_redraw();
                }
            }
            // web では DPR が変わっても (ズーム / 画面の移動) `Resized` が来ないことが
            // ある (#89)。scale を張り直さないとレイアウト幅がずれたままになる。
            // native は winit が続けて `Resized` を送るので、ここでは張り直さない。
            #[cfg(target_arch = "wasm32")]
            WindowEvent::ScaleFactorChanged { .. } => {
                if let (Some(w), Some(r)) = (self.window.as_ref(), self.renderer.as_mut()) {
                    let size = sabitori_window::surface_size(w, w.inner_size());
                    r.resize(size.width, size.height, w.scale_factor());
                    if let Some(scene) = self.scene.as_ref() {
                        scene.on_resize(&mut self.app, &r.gpu_context());
                    }
                    w.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                // Touch has exclusive ownership → ignore stray cursor moves.
                if self.primary_input == PrimaryInput::Touch {
                    return;
                }
                // 縁の持ち手を引っぱっている間は窓の枠だけ動かす (中身には渡さない)。
                // 位置は画面の上のカーソルから取る — 窓が動くので窓の中の座標は当てにならない。
                #[cfg(target_os = "macos")]
                if let Some(drag) = self.window_resize.as_ref() {
                    if let Some(w) = self.window.as_ref() {
                        crate::window_resize::update(w, drag);
                    }
                    return;
                }
                // 論理座標に直す。renderer が無い間は前の値のまま
                // (`pointer_moved_to` への代入が no-op になる)。
                let (x, y) = match self.renderer.as_ref() {
                    Some(r) => (position.x as f32 / r.scale_factor, position.y as f32 / r.scale_factor),
                    None => (self.mouse_x, self.mouse_y),
                };
                self.pointer_moved_to(x, y);
            }
            WindowEvent::CursorEntered { .. } => {
                // The pointer enters carrying whatever OS cursor the previous
                // window set (winit windows don't use macOS cursor rects, so the
                // OS doesn't reset it at the boundary). `apply_cursor` dedups
                // against `last_cursor` and skips `set_cursor` when the resolved
                // cursor matches it — so a stale `last_cursor` from our last time
                // on this window would suppress the re-set and leave the foreign
                // cursor (e.g. an I-beam) showing. Invalidate it; the next
                // CursorMoved (→ update_hover → apply_cursor) re-applies our own.
                // CursorEntered carries no coords, so we only reset here.
                self.last_cursor = None;
            }
            WindowEvent::CursorLeft { .. } => {
                if self.primary_input == PrimaryInput::Touch {
                    return;
                }
                self.hovered_id = None;
                // ウィンドウの外へ出たら押下も解除する。 解放イベントが別ウィンドウで
                // 起きると戻ってこないので、ここで消さないと押しっぱなしの見た目が残る。
                self.pressed_id = None;
                self.field_drag = None;
                // 掴んだまま外へ出た。**離しは別ウィンドウで起きて戻ってこない**ので、
                // ここで放さないと、カーソルを戻した瞬間にボタンを押していないのに
                // 面が指に付いてくる (すぐ上の `pressed_id` と同じ理由)。
                if self.bars.release() {
                    self.dirty = true;
                }
                #[cfg(target_os = "macos")]
                let button_held = crate::macos_drag::primary_button_held();
                #[cfg(not(target_os = "macos"))]
                let button_held = true;
                self.drag_left_window(button_held);
                self.app.on_cursor_left();
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Left,
                ..
            } => {
                if self.primary_input == PrimaryInput::Touch {
                    return;
                }
                if self.primary_input == PrimaryInput::None {
                    self.primary_input = PrimaryInput::Mouse;
                }
                self.press_primary();
                // 窓のつかみどころを押したなら、この押下を処理しているうちに窓へ渡す
                // (macOS のドラッグは「今処理中の押下」を OS に渡して始める)。
                if let (Some(gesture), Some(w)) = (self.window_gesture.take(), self.window.clone()) {
                    match gesture {
                        // macOS は OS に頼めないので、押した所から自分で引っぱる
                        #[cfg(target_os = "macos")]
                        WindowGesture::Resize(edge) => {
                            self.window_resize = crate::window_resize::begin(&w, edge);
                        }
                        _ => crate::titlebar::perform(&w, gesture),
                    }
                }
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Released,
                button: winit::event::MouseButton::Left,
                ..
            } => {
                if self.primary_input == PrimaryInput::Touch {
                    return;
                }
                // Primary mouse button released — release ownership.
                if self.primary_input == PrimaryInput::Mouse {
                    self.primary_input = PrimaryInput::None;
                }
                // 縁の持ち手を離した。押下はアプリに渡していないので、離しも渡さない。
                #[cfg(target_os = "macos")]
                if self.window_resize.take().is_some() {
                    self.update_hover();
                    return;
                }
                self.release_primary();
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Right,
                ..
            } => {
                if self.primary_input == PrimaryInput::Touch {
                    return;
                }
                self.press_secondary();
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Released,
                button: winit::event::MouseButton::Right,
                ..
            } => {
                if self.primary_input == PrimaryInput::Touch {
                    return;
                }
                self.release_secondary();
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Back,
                ..
            } => {
                self.app.on_navigate_back();
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Forward,
                ..
            } => {
                self.app.on_navigate_forward();
            }
            // 中ボタンの押下/解放もアプリへ転送（CAD系のドラッグパン用途）。#62
            WindowEvent::MouseInput { state, button: winit::event::MouseButton::Middle, .. } => {
                if self.primary_input == PrimaryInput::Touch {
                    return;
                }
                self.middle_button(state == winit::event::ElementState::Pressed);
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                if self.primary_input == PrimaryInput::Touch {
                    return;
                }
                let (delta_x, delta_y, precise) = crate::input_router::wheel_delta_px(delta);
                self.wheel(delta_x, delta_y, precise, crate::input_router::wheel_phase(phase));
            }
            // トラックパッドのピンチ (macOS / iOS)。 タッチパネルと違って
            // `WindowEvent::Touch` は一切来ないので、 ここを拾わないと
            // **マウス/トラックパッドの機械では `on_pinch*` が一度も鳴らない**
            // (#56)。 winit が配るのは増分なので、 `TrackpadPinch` で
            // 累積倍率に直してからタッチ側と同じ規約で渡す。
            //
            // 中心は winit が持っていないのでカーソル位置を使う。 拡大の軸と
            // しては実用上これが正しい (つまんだ先が寄ってくる)。
            WindowEvent::PinchGesture { delta, phase, .. } => {
                // 終わりは**無条件に**通す。 始めた後で下の門が閉じた場合
                // (タッチが主導権を取る等) でも、 ここを潜らせないと
                // `trackpad_pinch` が残って `on_pinch_end` が永久に来ない。
                if matches!(
                    phase,
                    winit::event::TouchPhase::Ended | winit::event::TouchPhase::Cancelled
                ) {
                    if self.trackpad_pinch.take().is_some() {
                        self.app.on_pinch_end();
                    }
                    return;
                }
                // タッチが主導権を持っている間は始めない (MouseWheel と同じ規約)。
                // 2 本指タッチのピンチが走っているなら、そちらが `on_pinch` の
                // 出し手 — 二重に鳴らさない。
                if self.primary_input == PrimaryInput::Touch || self.pinch.is_some() {
                    return;
                }
                // `Started` を取りこぼしても始められるようにしておく — 落ちると
                // 以降の `Moved` が全部無音になるため。
                if self.trackpad_pinch.is_none() {
                    self.trackpad_pinch = Some(TrackpadPinch::started());
                    self.app.on_pinch_start(self.mouse_x, self.mouse_y);
                    // `Started` 自身は倍率 1.0 の開始通知だけ。 delta は積まない。
                    if matches!(phase, winit::event::TouchPhase::Started) {
                        return;
                    }
                }
                if let Some(ref mut tp) = self.trackpad_pinch
                    && let Some(scale) = tp.apply(delta) {
                        self.app.on_pinch(scale, self.mouse_x, self.mouse_y);
                    }
            }
            // Touch events — first finger drives the primary flow (tap, scroll,
            // drag). A second finger promotes to a pinch gesture. Extra fingers
            // still surface as `InputEvent::Pointer*` for apps that want raw
            // multi-touch.
            //
            // Taps fire on release (not press) so we can distinguish tap-vs-scroll.
            WindowEvent::Touch(touch) => {
                let Some(r) = self.renderer.as_ref() else { return };
                let s = r.scale_factor;
                let x = touch.location.x as f32 / s;
                let y = touch.location.y as f32 / s;
                #[cfg(target_os = "ios")]
                {
                    // 押した瞬間の修飾キー (⌘ クリック)。winit は iOS では知らせてこない。
                    if touch.phase == winit::event::TouchPhase::Started {
                        self.modifiers = crate::ios_pointer::touch_modifiers();
                    }
                    // iPad のマウス・トラックパッドのタッチは、指ではなくマウスとして。
                    if self.ios_mouse_touch(touch.phase, touch.id, x, y) {
                        return;
                    }
                }
                self.handle_touch(touch.phase, touch.id, x, y);
            }
            WindowEvent::DroppedFile(path) => self.file_dropped(path),
            WindowEvent::HoveredFile(path) => self.file_hovered(path),
            WindowEvent::HoveredFileCancelled => self.file_hover_cancelled(),
            WindowEvent::ModifiersChanged(mods) => {
                let state = mods.state();
                self.set_modifiers(Modifiers {
                    shift: state.shift_key(),
                    ctrl: state.control_key(),
                    alt: state.alt_key(),
                    meta: state.super_key(),
                });
            }
            // Android の「戻る」(ボタン / ジェスチャ) と「進む」は鍵として届く。マウスの
            // 横のボタンも Android が同じ鍵に直して送ってくる。デスクトップのマウスの
            // 戻る・進むボタンと同じ口に流す。押しっぱなしの繰り返しは見ない (マウスの
            // ボタンは 1 回押せば 1 回)。
            #[cfg(target_os = "android")]
            WindowEvent::KeyboardInput { event, .. }
                if matches!(
                    event.logical_key,
                    winit::keyboard::Key::Named(
                        winit::keyboard::NamedKey::BrowserBack | winit::keyboard::NamedKey::BrowserForward
                    )
                ) =>
            {
                if event.state == winit::event::ElementState::Pressed && !event.repeat {
                    if event.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::BrowserBack) {
                        self.app.on_navigate_back();
                    } else {
                        self.app.on_navigate_forward();
                    }
                    self.dirty = true;
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                // winit → Key の変換は sabitori_window::keymap に集約している
                // （3 ランタイム共通）。対応が無い名前付きキーは Other として
                // 届ける — 修飾キー単独押下を「何か押された」として観測する
                // 既存の挙動（選択解除ロジックが Other に依存）を保つため。
                let key = sabitori_window::keymap::key_from_event(&event)
                    .unwrap_or(Key::Other);
                let pressed = event.state == winit::event::ElementState::Pressed;
                // テキスト入力として送るべき文字の判定（制御文字の除去、Cmd 押下時の
                // 抑制、Alt を通すか等）は keymap::char_inputs に集約している。
                // 解放時は空を返すので、本体側の分岐と二重には効かない。
                let chars = sabitori_window::keymap::char_inputs(&event, self.modifiers);
                self.handle_key_input(key, pressed, chars);
            }
            WindowEvent::Ime(ime_event) => {
                let event = sabitori_window::keymap::input_from_ime(&ime_event);
                self.dispatch_text_event(&event);
            }
            WindowEvent::RedrawRequested => {
                let frame_t0 = Instant::now();
                // Ticks moved to `about_to_wait` so they run on a fixed
                // 16ms cadence independent of redraw decisions. By the time
                // this handler fires, animator/app state for the current
                // frame is already up to date; we just lay out + draw.

                // iOS: winit's own `WinitUIView` conforms to `UIKeyInput`, so
                // `set_ime_allowed(true)` makes it first responder and raises the
                // software keyboard; typed text arrives as `WindowEvent::Keyboard-
                // Input` (routed above) with no extra shim. Gate the keyboard on
                // focus so it only shows while a text field is focused.
                #[cfg(target_os = "ios")]
                {
                    // Hidden UITextField owns the keyboard (full UITextInput → Japanese
                    // marked-text composition works). Its editingChanged deltas arrive as
                    // Text/Backspace, routed here like physical keys.
                    if let Some(w) = self.window.as_ref() {
                        crate::ios_keyboard::ensure_attached(w);
                    }
                    // 出す・しまうは組み直した後で決める (`build_frame` の後ろ)。
                    for ev in crate::ios_keyboard::drain() {
                        match ev {
                            crate::ios_keyboard::KbEvent::Text(s) => {
                                for ch in s.chars().filter(|c| !c.is_control()) {
                                    self.dispatch_text_event(&InputEvent::CharInput(ch));
                                }
                            }
                            crate::ios_keyboard::KbEvent::Backspace => {
                                let e = InputEvent::KeyInput { key: Key::Backspace, pressed: true, modifiers: self.modifiers };
                                self.dispatch_text_event(&e);
                            }
                            // Android と同じく、キーの道 (アプリが先、既定動作があと)。
                            crate::ios_keyboard::KbEvent::Enter => self.handle_key_input(Key::Enter, true, Vec::new()),
                            // 変換中の文字はデスクトップの IME と同じく preedit で、確定した
                            // 文字は commit で渡す。打った文字として送ると、確定前の文字が
                            // 確定したものと見分けられない。
                            crate::ios_keyboard::KbEvent::Preedit { text, cursor } => {
                                self.dispatch_text_event(&InputEvent::ImePreedit { text, cursor });
                            }
                            crate::ios_keyboard::KbEvent::Commit(text) => {
                                self.dispatch_text_event(&InputEvent::ImeCommit { text });
                            }
                            // ハードウェアのキー (Esc・矢印・Ctrl+…)。winit が修飾キーを
                            // 知らせてこないので、そのキーの分だけ差し替えて配る。
                            crate::ios_keyboard::KbEvent::Key { key, modifiers, chars, pressed } => {
                                let held = std::mem::replace(&mut self.modifiers, modifiers);
                                self.handle_key_input(key, pressed, chars);
                                self.modifiers = held;
                            }
                        }
                    }
                    // マウスのホイールと右ボタン。winit の iOS の view は指しか渡さない
                    // ので、view に足した認識器 (`ios_pointer`) が拾ったものをここで配る。
                    if let Some(w) = self.window.as_ref() {
                        crate::ios_pointer::ensure_attached(w);
                    }
                    for ev in crate::ios_pointer::drain() {
                        self.ios_pointer_event(ev);
                    }
                }

                // Web: canvas には入力要素が無いので、隠し `<textarea>` に
                // 実際のテキスト入力セッションを張らせて、そこで起きたことを
                // 汲む (#73)。iOS の上のブロックと同じ形。
                //
                // **欄の矩形を毎フレーム渡す**のが要点。ソフトキーボードは
                // 「ユーザー操作のハンドラの中で focus()」しないと出ないので、
                // pointerup の中で Rust に問い合わせる余裕が無い。
                #[cfg(target_arch = "wasm32")]
                {
                    crate::web_ime::ensure_attached();

                    // 伏字の欄は別に渡す — そちらはパスワードの入力要素で受ける。
                    let mut field_rects: Vec<sabitori_core::Rect> = Vec::new();
                    let mut secure_rects: Vec<sabitori_core::Rect> = Vec::new();
                    for r in self.last_build.iter().flat_map(|b| &b.hit_regions) {
                        let Some(field) = r.id.as_deref().and_then(|id| self.managed_text_field(id)) else {
                            continue;
                        };
                        field_rects.push(r.rect);
                        if field.is_secure() {
                            secure_rects.push(r.rect);
                        }
                    }
                    crate::web_ime::set_fields(field_rects);
                    crate::web_ime::set_secure_fields(secure_rects);

                    let on_a_field = self
                        .focused_id
                        .as_deref()
                        .is_some_and(|id| self.managed_text_field(id).is_some());
                    crate::web_ime::set_secure(self.focused_field_is_secure());
                    crate::web_ime::set_active(on_a_field, self.managed_ime_area());

                    for e in crate::web_ime::drain() {
                        self.dispatch_text_event(&e);
                    }

                    // URL と戻るボタン (#74)。アプリが名乗る断片を押し、
                    // 戻る / 進む / 起動時の URL を渡す。
                    crate::web_history::ensure_attached();
                    if let Some(fragment) = crate::web_history::take() {
                        self.app.on_url_changed(&fragment);
                        self.dirty = true;
                    }
                    crate::web_history::sync(self.app.url_fragment().as_deref());

                    // 切り取りは「クリップボードへ書けてから消す」(issue #33)。
                    // 書けたかを知っているのはブラウザの `cut` イベントなので、
                    // 合図を汲んでからここで消す。
                    if crate::web_ime::take_cut_written() {
                        self.cut_focused_selection();
                    }
                    // `copy` / `cut` は同期で答える必要があり、Rust へ問い合わせる
                    // 余裕が無い。入力を反映した**この時点の**選択を置いておく。
                    crate::web_ime::set_selection(self.clipboard_selection());
                }

                // Read the surface geometry through a shared borrow and let it
                // end here: `build_frame` below needs `&mut self`, so the
                // renderer can't stay borrowed across it. It is re-acquired
                // mutably once the trees are built.
                let Some((scale, w, h)) = self.renderer.as_ref().map(|r| {
                    let scale = r.scale_factor;
                    // Quantize to 2px grid to prevent layout jitter from sub-pixel viewport changes
                    let w = ((r.surface_config.width as f32 / scale) * 0.5).floor() * 2.0;
                    let h = ((r.surface_config.height as f32 / scale) * 0.5).floor() * 2.0;
                    (scale, w, h)
                }) else { return; };
                let mut tr = match self.text_renderer.take() {
                    Some(t) => t,
                    None => return,
                };

                // Pick up a live font-family change (font picker) before
                // measuring; the measure cache isn't keyed on the face, so bust
                // it when the font actually changes. Both families are read
                // here — the monospace one used to be alone, so a picker that
                // changed the proportional face was silently ignored.
                let family_changed = tr.set_preferred_family(self.app.preferred_font_family());
                let mono_changed =
                    tr.set_preferred_monospace_family(self.app.preferred_monospace_family());
                if family_changed || mono_changed {
                    self.measure_cache.borrow_mut().clear();
                }

                // Bake glyphs at the display's scale factor so text is crisp on
                // HiDPI (logical layout is unaffected — see TextRenderer::scale_factor).
                // The setter flushes the atlas when the scale changes (display
                // move between different-DPR screens) so old-scale bitmaps
                // don't accumulate until the atlas fills.
                tr.set_scale_factor(scale);

                // Build this frame's trees. The measurer borrows `tr` and a
                // cloned handle to the measure cache — both locals — so
                // `build_frame` can take `&mut self` at the same time.
                let cache = std::rc::Rc::clone(&self.measure_cache);
                let FrameBuild { mut build_result, overlay_build } = {
                    let measurer = crate::bridge::TextRendererMeasurer::new(&mut tr, &cache);
                    self.build_frame(w, h, &measurer)
                };
                let frame_built = Instant::now();

                // iOS: ソフトキーボードを出す・しまう。決まりは `keyboard_gate` —
                // 出すのはタップと、入力の直後に焦点が文字の欄へ移ったとき (ボタンで
                // 開いた検索欄・メニューの「名前を変更」)。焦点だけを見て出すと、焦点が
                // 最初から決まっている端末で起動と同時にせり上がる。
                // **組み直した後**に決める: 焦点 (`focused_id`) と欄の「焦点がある」
                // (アプリの `ime_allowed` が見る) がそろうのは `build_frame` の中
                // (`adopt_managed`)。前で決めると 1 フレーム古い答えで出してしまい、
                // 描くものが無ければそのまま寝て、しまう番が来なかった。
                #[cfg(target_os = "ios")]
                {
                    let ime = self.app.ime_allowed();
                    let action = self.keyboard_gate.on_frame(self.focused_id.as_deref(), ime, Instant::now());
                    let why = || format!("gate: focus={:?} ime_allowed={ime}", self.focused_id);
                    match action {
                        crate::keyboard_gate::KeyboardAction::Show => crate::ios_keyboard::set_active_for(true, why),
                        crate::keyboard_gate::KeyboardAction::Hide => crate::ios_keyboard::set_active_for(false, why),
                        crate::keyboard_gate::KeyboardAction::Keep => {}
                    }
                }

                // `tr` was taken out of `self`; every path from here on must put
                // it back, or the next frame bails at the `take()` above and the
                // window goes permanently blank.
                let Some(renderer) = self.renderer.as_mut() else {
                    self.text_renderer = Some(tr);
                    return;
                };

                // はみ出しの目印は overlay_list に積むので、描く物を起こす前に (#95)。
                self.overflow_debug.flag(&mut build_result, overlay_build.as_ref());
                // 外付け overlay の描画と当たり領域を畳み込む。**scene_app と
                // 同じ関数を通す** — 手で書くと片方が忘れられる (#84)。
                crate::runtime_shared::absorb_overlay(&mut build_result, overlay_build);
                #[cfg(target_os = "macos")]
                if let Some(window) = self.window.as_ref() {
                    self.backdrop_views.sync(window, &build_result.backdrops);
                }

                // 層 0 → 上げた層 → 上掛け を、**木の順に** 1 つのパスで描く。
                // 以前は層ごとに「矩形 → 画像 → … → 文字」と種類でまとめて描いていたので、
                // 同じ層で重なると下の要素の文字や画像が上の箱に透けた (#126)。
                // 選択などの対象にするのは上掛け以外 (上掛けは前から対象外)。
                let mut lists: Vec<(&sabitori_core::render_list::RenderList, bool)> =
                    vec![(&build_result.render_list, true)];
                lists.extend(build_result.layer_lists.iter().map(|(_, l)| (l, true)));
                lists.push((&build_result.overlay_list, false));
                let mut frame = OrderedFrame::extract(&lists, &mut tr);
                // text_layouts は次フレームの mouse 入力 / Cmd+C で使うので保存。
                self.text_layouts = std::mem::take(&mut frame.text_layouts);
                // View 切替で selection が無効になる場合に clear。
                Self::invalidate_stale_selection(
                    &mut self.selection,
                    &mut self.selecting,
                    &self.text_layouts,
                );
                // 変わったら、もう 1 枚描く。この枚の view は古い範囲で組んで
                // いる (`ctx.text_selection()` も、アプリが `on_selection_changed`
                // で変えた状態も、次の枚から効く)。lazy_render だと、描き直す
                // 理由が無いまま止まり、選択の近くのメニューが出ない。
                self.selection_redraw |= Self::sync_selection(
                    &mut self.app,
                    &mut self.selection,
                    &mut self.selecting,
                    &self.text_layouts,
                    &mut self.selection_snapshot,
                );
                let (sel_bg, sel_fg) = match self.app.selection_style() {
                    Some((bg, fg)) => (bg, Some(fg.to_array())),
                    None => (sabitori_core::Color::new(0.31, 0.55, 0.95, 0.35), None),
                };
                // 文字の下に敷く物は、**その文字のグリフの直前**に描く (木の順で描くので、
                // 末尾に足すと後ろの箱の上に出る)。検索のハイライトとリンクの下線は
                // `OrderedFrame::extract` が敷いた。ここでは選択 → つまみ を重ねる。
                for layout in &self.text_layouts {
                    let one = std::slice::from_ref(layout);
                    let mut under = Vec::new();
                    let sel_rects = Self::compute_selection_rects(self.selection.as_ref(), one, sel_bg);
                    if let (Some(fg), Some(range)) = (sel_fg, frame.text_glyphs.get(&layout.text_idx)) {
                        let range = range.start as usize..range.end as usize;
                        Self::recolor_selected_glyphs(&mut frame.glyphs[range], &sel_rects, fg);
                    }
                    under.extend(sel_rects);
                    under.extend(Self::selection_handle_rects(
                        self.selection_handles,
                        self.selection.as_ref(),
                        one,
                        sel_bg,
                    ));
                    frame.under_text(layout.text_idx, under);
                }

                let device = renderer.device.clone();
                let queue = renderer.queue.clone();
                let mut ir = self.image_renderer.take();
                let mut rr = self.ring_renderer.take();
                let mut lr = self.line_renderer.take();
                let mut gr = self.group_renderer.take();
                let mut fr = self.fill_renderer.take();
                {
                    let mut r = UiRenderers {
                        images: ir.as_mut(),
                        rings: rr.as_mut(),
                        lines: lr.as_mut(),
                        text: &mut tr,
                        groups: gr.as_mut(),
                        fills: fr.as_mut(),
                    };
                    frame.upload(renderer, &mut r, &device, &queue);
                    // 3D シーン (`run_scene`) なら、シーンを描いてから UI を重ねる。
                    match self.scene.as_ref() {
                        Some(scene) => {
                            let app = &mut self.app;
                            let _ = renderer.render_scene_then_frame(
                                |scene_ctx| scene.render_scene(app, scene_ctx),
                                |pass, gpu| frame.draw(gpu, &r, pass),
                            );
                        }
                        None => {
                            let _ = renderer.render_frame(|pass, gpu| frame.draw(gpu, &r, pass));
                        }
                    }
                }
                // フレーム境界。テクスチャ LRU の世代をここで進める (#43)。
                if let Some(ir) = ir.as_mut() {
                    ir.end_frame();
                }
                self.image_renderer = ir;
                self.ring_renderer = rr;
                self.line_renderer = lr;
                self.group_renderer = gr;
                self.fill_renderer = fr;
                let drawn_build = build_result;

                self.commit_build(drawn_build);
                frame_stats::record(
                    frame_t0,
                    frame_built,
                    self.renderer.as_ref().map(|r| r.last_acquire_ms).unwrap_or(0.0),
                );

                // If the atlas overflowed this frame (glyphs dropped → blank
                // text), force one more frame so maybe_recover_atlas can flush +
                // re-shape. Read before moving `tr` back; survives the
                // `dirty = false` reset below via its own flag. Guard against a
                // spin: if this WAS the forced recovery frame and it STILL
                // overflowed, the frame's glyph set genuinely exceeds the atlas
                // — stop forcing (one glitch frame beats a busy loop).
                let overflowed = tr.atlas_overflowed();
                self.atlas_recover_pending = overflowed && !self.atlas_recover_pending;
                self.text_renderer = Some(tr);
                // Frame finished — invalidate the dirty flag so lazy mode
                // can park the next about_to_wait until something changes.
                self.dirty = false;
                // 選択が変わった枚なら、新しい範囲で view を組み直す (1 回だけ —
                // 次の枚では範囲が同じなので止まる)。
                if std::mem::take(&mut self.selection_redraw) {
                    self.dirty = true;
                }
                // 1 枚描いた (#69 のスクリーンショットは、描く前に撮ると
                // 真っ白になるのでここを合図にする)。
                #[cfg(not(target_arch = "wasm32"))]
                self.shooter.note_drew();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // 帯に描いた閉じるボタン。フレームの間引きより前に見る (間引かれた周回でも閉じる)。
        if self.app.take_close_request() {
            self.closed = true;
            return;
        }
        // マウスと IME の文字列は描画と無関係に変わるので、間引きより前に汲む。
        #[cfg(target_os = "android")]
        self.poll_android_pointer();
        #[cfg(all(target_os = "android", feature = "android-game-activity"))]
        self.poll_android_keyboard();
        let elapsed = self.last_frame.elapsed();
        // Default 8ms (~120Hz). App can override via `target_frame_interval`.
        let target = self.app.target_frame_interval();
        // 携帯: 寝ている間は、起こされる (入力・`sabitori::wake`) まで周回しない。
        // ほかの理由で起きても (iPad では周回のすぐ後に毎回起こされていた)、次の
        // 見回りの時刻を予約し直すだけにする。
        #[cfg(any(target_os = "ios", target_os = "android"))]
        let target = if self.parked && !self.dirty && !crate::wake::pending() { MOBILE_IDLE_POLL } else { target };

        // iOS: 画面の書き換えの合図 (`ios_frame_clock`) が回っている間は、フレーム
        // はその合図で始める (書き換え 1 回に 1 枚、等間隔)。タイマーで始めて
        // いたときは、画面に出ている時間が 12.5ms と 20.8ms で交互になっていた。
        // 合図より短い間隔をアプリが求めていなければ (60Hz を頼んだのに画面が
        // 120Hz) 1 つおきに。
        // 合図の揺れで 1 枚落とさないよう、間隔は少し甘く見る。
        #[cfg(target_os = "ios")]
        let ticked = crate::ios_frame_clock::running();
        #[cfg(not(target_os = "ios"))]
        let ticked = false;
        // iOS: 裏にいるあいだは時刻を予約しない ([`nap_in_background`])。回すのは
        // 裏に回った直後の 1 周と、`sabitori::wake` で起こされたときだけ。
        if cfg!(target_os = "ios") && self.occluded {
            if nap_in_background(self.parked, crate::wake::pending()) {
                event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
                return;
            }
        } else if ticked {
            #[cfg(target_os = "ios")]
            if !(crate::ios_frame_clock::take_due() && elapsed + std::time::Duration::from_millis(2) >= target) {
                event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
                return;
            }
        }
        // Park the loop until the next 16ms boundary if we're early.
        else if elapsed < target {
            event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
                Instant::now() + (target - elapsed),
            ));
            return;
        }

        let dt = elapsed.as_secs_f32().min(0.05);
        self.last_frame = Instant::now();
        // この周回で `poll_dirty` をたずねる。これより後の `wake` はまた起こす。
        crate::wake::taken();

        // 支援技術からの操作 (押す / 焦点を移す) を、ふつうの操作と同じ道へ。
        #[cfg(not(target_arch = "wasm32"))]
        self.pump_a11y_requests();
        // 実行時に積まれたフォントを組版へ入れる (#75 の 13)。
        self.apply_pending_fonts();

        // Run all ticks on the fixed cadence. They drive animations
        // (style spring, scroll spring, presence) and app-side async
        // drains (e.g. mpsc channel polls). Cheap enough to run every
        // frame even when we end up not redrawing.
        // `desired_focus` の反映は `advance` / `build_frame` の中 (#28)。
        // ここに書くと Harness からは一度も通らない。
        self.advance(dt);
        // tick やイベントで題が変わっていたら主窓へ。
        #[cfg(not(target_arch = "wasm32"))]
        self.sync_title();
        // 外からのファイルのドラッグ: 落とされた分をまとめて渡すか、カーソルを追う。
        if !self.flush_file_drop() {
            self.poll_file_drag_pos();
        }
        // Displays can appear, vanish, or be re-arranged between any
        // two frames. Checked right after `advance` so the app has just
        // had the chance to notice and raise the flag, and before the
        // build/draw below — otherwise this frame would paint through
        // windows that no longer match the layout the app just adopted.
        //
        // `advance` 自体ではなくここに置くのは、あちらを Harness が共有して
        // いるため (#28)。ヘッドレスに OS ウィンドウも event_loop も無い。
        #[cfg(not(target_arch = "wasm32"))]
        if self.app.take_window_reconcile() {
            self.reconcile_extras(event_loop);
        }
        // Anchor the platform IME (conversion / candidate window) at the app's
        // caret. Polled every frame but deduped — only re-sent when the caret
        // rect changes — so the Cocoa call doesn't fire 125×/sec. Without this,
        // winit leaves the area at the window origin and the candidate window
        // sits in the top-left.
        // アプリが明示した矩形が最優先。 無ければ、 フォーカス中の登録済みテキスト欄
        // から自動で算出する — その欄の画面矩形はレイアウト済みで `hit_regions` に
        // あり、 キャレットの x は表示文字列を実フォントで測れば出る。 つまり
        // ランタイムは必要な材料を全部持っている。 アプリが `ime_cursor_area` を
        // 書かなくても、 変換候補は正しい位置に出る。
        let ime_area = self.app.ime_cursor_area().or_else(|| self.managed_ime_area());
        if ime_area != self.last_ime_area {
            self.last_ime_area = ime_area;
            if let (Some(w), Some((x, y, cw, ch))) = (self.window.as_ref(), ime_area) {
                w.set_ime_cursor_area(
                    winit::dpi::LogicalPosition::new(x, y),
                    winit::dpi::LogicalSize::new(cw, ch),
                );
                // iOS: winit は何もしない。キーボードを持つ隠しの入力欄をそこへ動かす
                // (変換候補と、入力ソースを切り替えたときの a / あ がそこに出る)。
                #[cfg(target_os = "ios")]
                crate::ios_keyboard::set_caret_area(x, y, ch);
            }
        }
        // Enable/disable the platform IME per app policy (deduped). Disabling
        // cancels an in-flight composition, so a dialog closing mid-composition
        // doesn't leave an orphaned candidate window.
        // 伏字の欄に焦点があるあいだは IME を切る。変換中の文字列は preedit と
        // して**平文のまま**欄に出るので、伏字の意味が無くなる (#61)。
        #[cfg(not(target_os = "android"))]
        let ime_allowed = self.app.ime_allowed() && !self.focused_field_is_secure();
        // Android では「IME を許す」がソフトキーボードを出すことなので、何かに
        // 焦点があるあいだだけにする (iOS の `set_active` と同じ条件)。伏字の欄
        // でもキーボードは要る。
        #[cfg(target_os = "android")]
        let ime_allowed = self.app.ime_allowed() && self.focused_id.is_some();
        if ime_allowed != self.last_ime_allowed {
            self.last_ime_allowed = ime_allowed;
            if let Some(w) = self.window.as_ref() {
                // Android: 焦点が移っただけではキーボードをせり上げない (設定から端末へ
                // 戻っただけで出ていた)。出すのは焦点を受ける所のタップ (`handle_touch`)、
                // ここはしまう側だけ。タップで出したキーボードは明示の要求で出ている
                // ので、しまうのも明示で頼む — winit の `set_ime_allowed(false)` は
                // 「暗黙に出した物だけ」(HIDE_IMPLICIT_ONLY) で、それには効かない。
                #[cfg(target_os = "android")]
                if !ime_allowed {
                    let _ = w;
                    if let Some(app) = sabitori_window::android::app() {
                        app.hide_soft_input(false);
                    }
                }
                // iOS: キーボードは隠しの UITextField (`ios_keyboard`) が持つ。winit の
                // `set_ime_allowed(true)` は winit の view を first responder にして、
                // 変換のできない (UIKeyInput だけの) キーボードを出してしまう。
                #[cfg(target_os = "ios")]
                let _ = w;
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                w.set_ime_allowed(ime_allowed);
            }
        }
        // Layout / focus may have changed since the last pointer event —
        // keep the capture snapshot current once per tick.
        self.push_ui_capture();
        // 判定そのものは [`DrawGate`] が持つ — 材料を集めるのがここ、
        // 決めるのは向こう。 ヘッドレスに試せる形にしてある (#53)。
        let gate = DrawGate {
            lazy: self.app.lazy_render(),
            dirty: self.dirty,
            // `poll_dirty` は「問うと下りる」ので 1 フレームに 1 回だけ呼ぶ。
            app_dirty: self.app.poll_dirty(),
            app_animating: self.app.is_animating(),
            runtime_animating: self.runtime_animating(),
            caret_blinking: self.caret_blinking(),
            atlas_recover_pending: self.atlas_recover_pending,
            images_arrived: !self.image_pending.lock().unwrap().is_empty(),
            tasks_arrived: self.app.tasks().is_some_and(|t| t.has_ready()),
            relayout_pending: self.relayout_pending,
            occluded: self.occluded,
        };
        self.note_draw_gate(&gate);
        let must_draw = gate.must_draw();

        // 主窓が隠れていても、別窓は見えていることがある — 主窓より大きな板
        // (ファイラの Quick Look) を前に浮かせると、主窓は**完全に覆われて**
        // occluded になる。そのとき主窓の描画と一緒に、タスクの結果を当てるのも
        // 別窓の描き直しも止まり、板が固まって見えた。主窓は描かないまま、
        // 結果を当てて別窓だけ描き直す。主窓は見えた瞬間に描き直す (Occluded の
        // 処理が dirty を立てる) ので、ここで dirty を下ろしてよい — 下ろさないと
        // 別窓を毎刻み描き続ける。
        if gate.extras_only(!self.extras.is_empty()) {
            if let Some(tasks) = self.app.tasks().cloned() {
                for apply in tasks.drain() {
                    apply(&mut self.app);
                }
            }
            for extra in self.extras.values() {
                extra.window.request_redraw();
            }
            self.dirty = false;
        }

        // 落ち着いたら 1 枚撮って終わる (#69)。`must_draw` が下りたフレームが
        // 「描くものが無くなった」= 非同期のロードも含めて落ち着いた合図。
        #[cfg(not(target_arch = "wasm32"))]
        if self.shooter.armed() {
            if let Some(frame) = self.renderer.as_mut().and_then(|r| r.take_captured())
                && self.shooter.write(frame) {
                    event_loop.exit();
                    return;
                }
            if self.shooter.should_request(!must_draw) {
                self.shooter.mark_requested();
                if let Some(r) = self.renderer.as_mut() {
                    r.request_capture();
                }
                // 読み戻すにはもう 1 枚描く必要がある。
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
        }

        if must_draw {
            if let Some(w) = self.window.as_ref() {
                frame_stats::note_request();
                w.request_redraw();
            }
            // Extras share the same redraw cadence as the primary —
            // particle bursts, animated overlays etc. need every-frame
            // updates while is_animating() is true. Their own pointer
            // changes (hover, wheel) request a redraw of that window
            // directly, so piggybacking here covers the app-driven rest.
            for extra in self.extras.values() {
                extra.window.request_redraw();
            }
        } else {
            // 別窓の管理スクロールがばねで動いている間は、その窓だけ描き直す
            // (主窓まで組み直すことはない)。
            for extra in self.extras.values() {
                if extra.pointer.animating() {
                    extra.window.request_redraw();
                }
            }
        }

        // Schedule the next wakeup at the 16ms boundary. Without this the
        // loop would either spin (Poll) or sleep forever (Wait).
        //
        // 携帯: 裏にいるあいだは描く先が無い。起こされるまで寝る。Android は電池の
        // ため、iOS は戻ったときに固まらないため ([`nap_in_background`])。
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if self.occluded {
            #[cfg(target_os = "ios")]
            {
                self.parked = true;
                crate::ios_frame_clock::run(None);
            }
            event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
            return;
        }
        // 携帯 (iOS / Android): 描くものが無ければ寝る。次に周回するのは、起こ
        // されたとき (入力・`sabitori::wake`) か、[`MOBILE_IDLE_POLL`] 後の見回り。
        // デスクトップのように 16ms ごとに `poll_dirty` をたずね続けると、描か
        // なくても iPad で CPU 6% を使い続け、電池が減っていた。見回りは、
        // `wake` を呼ばない変化 (別スレッドの結果など) を取りこぼさないため。
        // 長押しを数えている間は、指が止まっていてもイベントが来ないので回し続ける。
        // (iOS で 16ms の予約を回し続けると、ソフトキーボードの入力が届かなく
        // なったことがある。寝ている間の予約は 0.25 秒なので、その形にはならない。)
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            self.parked = !(must_draw || self.long_press_pending());
            // iOS: 描くものがある間は画面の合図で回る (次の周回はその合図が起こす)。
            // 寝るときは止める — 回したままだと書き換えのたびに起こされる。
            #[cfg(target_os = "ios")]
            {
                let rate = crate::ios_frame_clock::rate_for(self.app.target_frame_interval());
                crate::ios_frame_clock::run((!self.parked).then_some(rate));
                if !self.parked {
                    event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
                    return;
                }
            }
            let next = if self.parked { MOBILE_IDLE_POLL } else { target };
            event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(self.last_frame + next));
        }
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
            self.last_frame + target,
        ));
    }

    /// Android: アプリが裏に回り、窓の描画面が取り上げられた。戻るまで描かない
    /// (隠れた窓と同じ扱い)。ほかの OS では来ない。
    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        #[cfg(target_os = "android")]
        {
            // 窓が取り上げられる前に面を手放す。戻ったときの張り替えが通るように。
            if let Some(r) = self.renderer.as_mut() {
                r.release_surface();
            }
            if !self.occluded {
                self.occluded = true;
                self.app.on_visibility_changed(false);
            }
        }
    }
}

impl<A: DeclarativeApp> AppState<A> {
    /// Android: 裏から戻った。新しい描画面に張り替えて描き直す。
    #[cfg(target_os = "android")]
    fn resume_surface(&mut self) {
        let (Some(window), Some(renderer)) = (self.window.clone(), self.renderer.as_mut()) else { return };
        if renderer.recreate_surface(window.clone()) {
            let size = window.inner_size();
            renderer.resize(size.width, size.height, window.scale_factor());
        }
        if self.occluded {
            self.occluded = false;
            self.app.on_visibility_changed(true);
        }
        self.dirty = true;
        window.request_redraw();
    }

    /// Android: アプリの Activity が渡してきたマウス ([`crate::android_pointer`]) を、
    /// デスクトップの `CursorMoved` / `MouseInput` / `MouseWheel` と同じ道で配る。
    #[cfg(target_os = "android")]
    fn poll_android_pointer(&mut self) {
        use crate::android_pointer::PointerEvent;
        // 座標を論理 px に直せるようになるまで、ためておく。
        let Some(scale) = self.renderer.as_ref().map(|r| r.scale_factor) else { return };
        for (mods, ev) in crate::android_pointer::drain() {
            // 指が主導権を持っている間は見送る (デスクトップと同じ門)。
            if self.primary_input == PrimaryInput::Touch {
                continue;
            }
            self.dirty = true;
            if mods != self.modifiers {
                self.set_modifiers(mods);
            }
            match ev {
                PointerEvent::Moved { x, y } => self.pointer_moved_to(x / scale, y / scale),
                PointerEvent::Pressed(InputMouseButton::Left) => {
                    self.primary_input = PrimaryInput::Mouse;
                    self.press_primary();
                }
                PointerEvent::Released(InputMouseButton::Left) => {
                    self.primary_input = PrimaryInput::None;
                    let pressed = self.clicks.last();
                    self.release_primary();
                    self.click_raises_keyboard(pressed);
                }
                PointerEvent::Pressed(InputMouseButton::Right) => self.press_secondary(),
                PointerEvent::Released(InputMouseButton::Right) => self.release_secondary(),
                PointerEvent::Pressed(InputMouseButton::Middle) => self.middle_button(true),
                PointerEvent::Released(InputMouseButton::Middle) => self.middle_button(false),
                PointerEvent::Wheel { dx, dy } => {
                    let notch = winit::event::MouseScrollDelta::LineDelta(dx, dy);
                    let (dx, dy, precise) = crate::input_router::wheel_delta_px(notch);
                    self.wheel(dx, dy, precise, sabitori_input::WheelPhase::Moved);
                }
                PointerEvent::Glide { dx, dy, phase } => self.wheel(dx / scale, dy / scale, true, phase),
            }
        }
    }

    /// Android: マウスのクリック (`pressed`: 押した所と連続回数) でも、指のタップと
    /// 同じ所でソフトキーボードを出す。外付けキーボードがあれば出さない — 打鍵は
    /// もう届いていて、選ぶたびに画面の半分が隠れる。
    #[cfg(target_os = "android")]
    fn click_raises_keyboard(&mut self, pressed: Option<(sabitori_core::Point, u32)>) {
        let Some((at, count)) = pressed else { return };
        let dragged = (self.mouse_x - at.x).hypot(self.mouse_y - at.y) > CLICK_SLOP;
        if !dragged
            && !crate::android_keyboard::hardware()
            && self.app.ime_allowed()
            && self.app.tap_raises_keyboard(count)
            && let Some(app) = sabitori_window::android::app()
            && self.last_build.as_ref().is_some_and(|b| crate::runtime_shared::tap_wants_keyboard(b, at))
        {
            app.show_soft_input(false);
        }
    }

    /// Android (GameActivity): IME の文字列の変化を打鍵に直して流す。キーボードの
    /// 出し入れ (`last_ime_allowed`) に合わせて、読み始め・読み終わりも伝える。
    #[cfg(all(target_os = "android", feature = "android-game-activity"))]
    fn poll_android_keyboard(&mut self) {
        use crate::android_keyboard::KbEvent;
        let Some(app) = sabitori_window::android::app() else { return };
        // 外付けキーボードの打鍵は、アプリが IME を断っていても (`ime_allowed`:
        // Android ではソフトキーボードを出すかどうか) 焦点のある所に届く。変換した
        // 文字も同じにする。
        let hardware = crate::android_keyboard::hardware();
        let active = if hardware { self.focused_id.is_some() } else { self.last_ime_allowed };
        crate::android_keyboard::set_active(app, active);
        // 伏字の欄では分けない: 変換中の文字は平文のまま見える (#61)。
        let split = hardware && !self.focused_field_is_secure();
        for ev in crate::android_keyboard::drain(app, split) {
            self.dirty = true;
            match ev {
                KbEvent::Preedit { text, cursor } => {
                    self.dispatch_text_event(&InputEvent::ImePreedit { text, cursor });
                }
                KbEvent::Commit(text) => self.dispatch_text_event(&InputEvent::ImeCommit { text }),
                KbEvent::Text(s) => {
                    for ch in s.chars().filter(|c| !c.is_control()) {
                        self.dispatch_text_event(&InputEvent::CharInput(ch));
                    }
                }
                KbEvent::Backspace => self.handle_key_input(Key::Backspace, true, Vec::new()),
                KbEvent::Enter => self.handle_key_input(Key::Enter, true, Vec::new()),
            }
        }
    }
}

/// One frame's built element trees, before any GPU work touches them.
/// Produced by [`AppState::build_frame`].
pub(crate) struct FrameBuild {
    /// The main UI tree.
    pub(crate) build_result: BuildResult,
    /// The overlay tree — app `overlay_view` plus the tooltip and drag ghost —
    /// when any of those produced content this frame.
    pub(crate) overlay_build: Option<BuildResult>,
}

/// 1 フレーム分の「描くべきか」の判断材料。
///
/// 集めるのは `about_to_wait`、 決めるのはここ。 副作用が無いので
/// ヘッドレスに試せる — 既定を lazy にした以上、 **描かれない条件**の方が
/// 本番の挙動を決めるので、 そこをテストで押さえられる形にしてある (#53)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DrawGate {
    /// アプリが [`DeclarativeApp::lazy_render`] で名乗った値。
    /// `false` なら以下は全部無視して毎フレーム描く。
    pub(crate) lazy: bool,
    /// 前のフレーム以降に入力等のイベントが来た。
    pub(crate) dirty: bool,
    /// アプリが [`DeclarativeApp::poll_dirty`] で `true` を返した (一度きりの変化)。
    pub(crate) app_dirty: bool,
    /// アプリが [`DeclarativeApp::is_animating`] で `true` を返した (連続した動き)。
    pub(crate) app_animating: bool,
    /// ランタイム側のアニメーターのどれかが動いている
    /// ([`AppState::runtime_animating`])。
    pub(crate) runtime_animating: bool,
    /// フォーカス中の登録済みテキスト欄がキャレットを点滅させている
    /// ([`AppState::caret_blinking`])。
    pub(crate) caret_blinking: bool,
    /// グリフアトラスが溢れた直後。 次のフレームで flush + 再シェイプが要る。
    pub(crate) atlas_recover_pending: bool,
    /// 裏で読んでいた画像 (`image_url`) が届いて、キャッシュへ入るのを待っている。
    ///
    /// 届いた画像を入れるのは描くフレームの中なので、これが無いと
    /// **画像が届いても次に画面を触るまで出ない**
    /// ([#114](https://github.com/Mutafika/sabitori/issues/114) の確認で見つけた)。
    pub(crate) images_arrived: bool,
    /// [`Tasks`](crate::tasks::Tasks) の結果が届いて、当てられるのを待っている。
    ///
    /// 結果を当てる (`drain`) のは描くフレームの中なので、これが無いと
    /// **裏の読み込みが終わっても次に画面を触るまで反映されない** — 入力の無い
    /// 間に終わったものは全部 (一覧の読み込み、監視からの読み直し)。
    /// `images_arrived` と同じ形 (lustar のプレビュー欄で見つけた)。
    pub(crate) tasks_arrived: bool,
    /// 測れたスクロール枠の大きさが `view()` の見た値と違った (#99)。
    /// 前のフレームの寸法で決まる物 (`table` の列、`visible_range`) を正しい
    /// 寸法で組み直すために、もう 1 枚要る。
    pub(crate) relayout_pending: bool,
    /// 窓が**見えていない** (最小化、または別の窓に完全に覆われている)。
    ///
    /// 他のどの理由よりも強い — 見えない窓のために描いても、誰も見ないまま
    /// CPU と GPU を使うだけ ([#79](https://github.com/Mutafika/sabitori/issues/79))。
    /// 既定のフレーム間隔は 8ms で present mode も vsync を外しているので、
    /// 隠れたまま出力を出し続ける端末アプリは **125Hz で描き続けていた**。
    pub(crate) occluded: bool,
}

impl DrawGate {
    /// 食い違い (`relayout_pending`) **以外に**描く理由があるか。
    ///
    /// 食い違いで続けて描き直す回数の上限 ([`crate::scroll_sync::MAX_RELAYOUT_STREAK`])
    /// は「食い違いだけで描き続ける」のを止めるためのもの。入力やアニメで
    /// 描いているあいだに回数を積むと、アニメが止まった最後の 1 枚を組み直せ
    /// なくなるので、そのときは数え直す ([`AppState::note_draw_gate`])。
    pub(crate) fn has_other_reason(self) -> bool {
        !self.lazy
            || self.dirty
            || self.app_dirty
            || self.app_animating
            || self.runtime_animating
            || self.caret_blinking
            || self.atlas_recover_pending
            || self.images_arrived
            || self.tasks_arrived
    }

    /// 主窓は隠れていて描かないが、別窓 (`has_extras`) は描き直すべきか。
    /// 描く理由はあるのに主窓が隠れているとき。
    pub(crate) fn extras_only(self, has_extras: bool) -> bool {
        has_extras && self.occluded && (self.has_other_reason() || self.relayout_pending)
    }

    /// このフレームで redraw を出すべきか。
    pub(crate) fn must_draw(self) -> bool {
        // 見えていないなら描かない。`lazy_render` を切っていても同じ —
        // あれは「毎フレーム描いてほしい」であって「見えない窓も描いてほしい」
        // ではない。溜まった `dirty` は消さずに置いておき、見えた瞬間に描く。
        if self.occluded {
            return false;
        }
        self.has_other_reason() || self.relayout_pending
    }
}

/// What [`plan_extras`] decided to do with the live extra-window set.
/// (別窓は web に無いが、決め方は cfg 無しで置いてどの target でもテストする。)
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) struct ExtraPlan {
    /// Keys of live windows the app stopped declaring. Closed before
    /// anything else, so a key can be recycled onto a different display
    /// in the same pass without the old window lingering for a frame.
    pub(crate) close: Vec<String>,
    /// One entry per declared spec, **in declaration order**: `true`
    /// when a window with that key is already up (move it in place),
    /// `false` when it has to be created.
    pub(crate) reuse: Vec<bool>,
}

/// The decision half of [`AppState::reconcile_extras`], with no winit in it.
///
/// Keys are the identity of a window, not its position in the list — an
/// app that reorders `extra_windows()` between two frames must not cause
/// a single window to be torn down and rebuilt. Splitting the decision
/// out is what makes that testable: the winit half needs an event loop
/// and real displays, this half needs neither.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn plan_extras(wanted: &[String], live: &[String]) -> ExtraPlan {
    let wanted_set: std::collections::HashSet<&str> = wanted.iter().map(String::as_str).collect();
    let live_set: std::collections::HashSet<&str> = live.iter().map(String::as_str).collect();

    let mut close: Vec<String> = live
        .iter()
        .filter(|k| !wanted_set.contains(k.as_str()))
        .cloned()
        .collect();
    // `self.extras` is a HashMap, so `live` arrives in whatever order it
    // iterated. Sorting keeps the plan (and the tests) deterministic.
    close.sort();
    close.dedup();

    // A key can only be reused once — if the app declares the same key
    // twice, the second spec has no window of its own and would
    // otherwise silently move the first one instead of getting built.
    let mut used: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let reuse = wanted
        .iter()
        .map(|k| live_set.contains(k.as_str()) && used.insert(k.as_str()))
        .collect();

    ExtraPlan { close, reuse }
}

impl<A: DeclarativeApp> AppState<A> {
    /// Create one secondary window from its spec: OS window, GPU
    /// surface, per-window renderers, then register it under its key.
    ///
    /// Split out of `resumed` so `reconcile_extras` can add windows
    /// after startup — displays get plugged in and unplugged, and the
    /// set of extras is derived from them.
    #[cfg(not(target_arch = "wasm32"))]
    fn spawn_extra(&mut self, event_loop: &ActiveEventLoop, spec: ExtraWindow) {
        // Android の窓は Activity に 1 枚だけ。2 枚目は同じ面を取り合って落ちる。
        if cfg!(target_os = "android") {
            let _ = (event_loop, &spec);
            tracing::warn!("Android では別窓を開けない: {}", spec.title);
            return;
        }
        let mut attrs = WindowAttributes::default()
            .with_title(&spec.title)
            .with_inner_size(winit::dpi::LogicalSize::new(spec.size.0, spec.size.1))
            .with_min_inner_size(winit::dpi::LogicalSize::new(spec.min_size.0, spec.min_size.1));
        if let Some((x, y)) = spec.position {
            attrs = attrs.with_position(winit::dpi::LogicalPosition::new(x, y));
        }
        if spec.transparent {
            attrs = attrs.with_transparent(true);
        }
        if !spec.decorations {
            attrs = attrs.with_decorations(false);
        }
        if !spec.active {
            attrs = attrs.with_active(false);
        }
        if spec.on_top {
            attrs = attrs.with_window_level(winit::window::WindowLevel::AlwaysOnTop);
        }
        attrs = sabitori_window::background::apply_background_attrs(attrs);
        let extra_window = Arc::new(event_loop.create_window(attrs).unwrap());
        sabitori_window::background::finish_background_window(&extra_window);

        #[cfg(target_os = "macos")]
        {
            if let Some(blur) = spec.backdrop_blur {
                crate::macos_blur::attach_backdrop_blur(
                    &extra_window,
                    blur,
                    spec.backdrop_blur_top_strip_height,
                );
            }
            self.app.macos_configure_extra_window(&spec.key, &extra_window);
            // 焦点を取らない別窓 (Quick Look の板) にも指の動きを届ける — 無いとホバーが効かない。
            crate::macos_track::track_mouse_moved(&extra_window);
        }

        let mut extra_gpu = GpuRenderer::new_with_alpha(extra_window.clone(), spec.transparent);
        // Allocate the depth texture *before* setup_extra_scene so
        // the app's pipeline init can sample render targets that
        // include depth (matches SceneApp's setup ordering).
        if spec.scene_3d {
            extra_gpu.create_depth_texture();
        }
        let extra = init_renderers(&self.app, &extra_gpu);
        if spec.scene_3d {
            self.app.setup_extra_scene(&spec.key, &extra_gpu.gpu_context());
        }
        let id = extra_window.id();
        self.app.set_extra_window(&spec.key, extra_window.clone());
        self.extras.insert(id, ExtraWindowState {
            key: spec.key,
            window: extra_window,
            renderer: extra_gpu,
            text_renderer: extra.text,
            image_renderer: extra.image,
            ring_renderer: extra.rings,
            line_renderer: extra.lines,
            group_renderer: extra.groups,
            fill_renderer: extra.fills,
            measure_cache: std::cell::RefCell::new(crate::bridge::MeasureCache::new()),
            last_build: None,
            pointer: Default::default(),
            last_cursor: None,
            pinch: None,
            resize_handles: spec.resize_handles,
            #[cfg(target_os = "macos")]
            resize: None,
            scene_3d: spec.scene_3d,
            #[cfg(target_os = "macos")]
            backdrop_views: Default::default(),
        });
    }

    /// Re-query `extra_windows()` and make the live window set match it.
    ///
    /// Keys are the identity: a spec whose key already has a window is
    /// moved/resized in place (keeping its GPU surface and any 3D scene
    /// the app set up), a new key spawns a window, and a window whose
    /// key disappeared from the list is dropped.
    ///
    /// Called when the app raises `take_window_reconcile`, which for a
    /// desktop shell means the display layout changed underneath it.
    #[cfg(not(target_arch = "wasm32"))]
    fn reconcile_extras(&mut self, event_loop: &ActiveEventLoop) {
        let specs = self.app.extra_windows();
        let live: Vec<String> = self.extras.values().map(|ex| ex.key.clone()).collect();
        let wanted: Vec<String> = specs.iter().map(|s| s.key.clone()).collect();
        let plan = plan_extras(&wanted, &live);

        // Close first. Removing the state drops the last `Arc<Window>`
        // we hold, which closes the OS window.
        if !plan.close.is_empty() {
            self.extras.retain(|_, ex| !plan.close.contains(&ex.key));
        }

        let by_key: std::collections::HashMap<String, WindowId> = self
            .extras
            .iter()
            .map(|(id, ex)| (ex.key.clone(), *id))
            .collect();

        for (spec, reuse) in specs.into_iter().zip(plan.reuse) {
            match reuse.then(|| by_key.get(&spec.key)).flatten() {
                Some(id) => {
                    let Some(extra) = self.extras.get_mut(id) else { continue };
                    extra.resize_handles = spec.resize_handles;
                    // Resize before moving: on macOS a window whose new
                    // frame lands on a different display gets its
                    // backing scale re-evaluated on the move, and doing
                    // it in this order avoids a frame at the old size
                    // on the new display.
                    let _ = extra.window.request_inner_size(
                        winit::dpi::LogicalSize::new(spec.size.0, spec.size.1),
                    );
                    if let Some((x, y)) = spec.position {
                        extra
                            .window
                            .set_outer_position(winit::dpi::LogicalPosition::new(x, y));
                    }
                    extra.window.request_redraw();
                }
                None => self.spawn_extra(event_loop, spec),
            }
        }
    }

    /// ポインタが論理座標 `(x, y)` へ動いたときにランタイムがすること。
    ///
    /// 実機の `CursorMoved` と [`Harness::move_to`](crate::testing::Harness::move_to)
    /// の両方がここを通る。**片方にしか無い処理を作らないため**に括り出してある。
    ///
    /// 実際そうなっていた: Harness 側は `update_hover` しか呼んでおらず、
    /// `drag_manager.on_move` が無かった。`DragManager` は 5px の閾値をそこで見て
    /// `Pending` → `Active` に上げるので、Harness からはドラッグが永遠に成立せず、
    /// `on_drop` も `drag_ghost` も踏めなかった。おかげで「画像だけの overlay が
    /// 描かれない」がテストの外に居座り、実機で目視するまで見つからなかった
    /// ([#48](https://github.com/Mutafika/sabitori/issues/48),
    /// [#44](https://github.com/Mutafika/sabitori/issues/44))。
    ///
    /// `tick` を `advance` に括り出したのと同じ理由
    /// ([#28](https://github.com/Mutafika/sabitori/issues/28))。
    pub(crate) fn pointer_moved_to(&mut self, x: f32, y: f32) {
        self.mouse_x = x;
        self.mouse_y = y;
        // 掴んでいる間は帯の話だけ。hover もドラッグも選択も動かさない
        // （掴んだまま中身の上を横切るので、渡すと下の物が反応する）。
        let (grabbed, repaint) =
            self.bars.moved(self.last_build.as_ref(), &mut self.scroll_states, x, y);
        self.dirty |= repaint;
        if grabbed {
            return;
        }
        self.update_hover();
        self.app.on_pointer_move(self.mouse_x, self.mouse_y);
        // マウスの移動も `PointerMoved` として配る。 `InputEvent::PointerMoved`
        // の doc は "For mouse, fires for both hover and drag" と言っているのに、
        // このランタイムは touch 分しか出していなかった (`SabitoriApp` は出す)。
        // `on_pointer_move` は座標しか渡さないので、 修飾キーを見るには
        // こちらが要る — ⇧ドラッグの直交スナップのような「押している間だけ」の
        // 操作は、 動いている最中の状態が取れないと書けない。
        self.app.on_input(&InputEvent::PointerMoved {
            id: MOUSE_POINTER_ID,
            kind: PointerKind::Mouse,
            position: sabitori_core::Point::new(self.mouse_x, self.mouse_y),
            modifiers: self.modifiers,
        });
        self.drag_manager.on_move(self.mouse_x, self.mouse_y);
        // text selection drag: button held + selecting=true なら head を更新。
        // hit_test_text が None でも head は前の値を保持 (= 端の text 上で
        // 止まる、 巻き戻りで戻れる)。
        // テキスト欄を押したまま動かした: 欄の中の選択を伸ばす (解決は次の `view()`)。
        // クリックの手のぶれ (CLICK_SLOP 以内) では選ばない。
        if let Some(fd) = &mut self.field_drag {
            fd.moved |= (self.mouse_x - fd.from.x).hypot(self.mouse_y - fd.from.y) > CLICK_SLOP;
        }
        if let Some(fd) = self.field_drag.as_ref().filter(|fd| fd.extend && fd.moved)
            && let Some(field) = self.managed_text_field(&fd.id)
        {
            field.request_drag_point(self.mouse_x - fd.origin.x, self.mouse_y - fd.origin.y);
            self.dirty = true;
        }
        if self.selecting {
            // drag 中は最近傍 snap (strict=false)。 anchor は既に実テキスト上に
            // 立っているので、 段落の外へ払っても選択が伸び続けてよい。
            if let Some(head) = self.hit_test_text(self.mouse_x, self.mouse_y, false) {
                let snap = self
                    .text_layouts
                    .iter()
                    .find(|l| l.text_idx == head.0)
                    .map(|l| l.content.clone())
                    .unwrap_or_default();
                if let Some(ref mut sel) = self.selection {
                    sel.head = head;
                    sel.head_content = snap;
                }
            }
        }
    }

    /// Runtime state for `app` with no window or GPU resources attached yet.
    ///
    /// Everything that isn't a GPU resource is initialized here, so the state is
    /// already usable for what happens independently of rendering: input
    /// routing, animators, managed scroll, and [`Self::build_frame`].
    /// `resumed` fills in the window and the renderers afterwards.
    pub(crate) fn new(app: A) -> Self {
        let image_cache = std::sync::Arc::new(std::sync::Mutex::new(
            sabitori_core::image_cache::ImageCache::new(),
        ));
        let image_pending = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        // 画像ロードと非同期タスク (#64) は**同じ tokio** に載せる。GUI の道具が
        // ランタイムを 2 つ立てる理由は無いし、`Handle` だけを持ち回すと元の
        // `Runtime` が drop された瞬間に spawn が黙って効かなくなる
        // (`tasks::shared_runtime` の doc を参照)。
        #[cfg(not(target_arch = "wasm32"))]
        let image_ctx = crate::image_runtime::make_image_ctx(
            image_cache.clone(),
            image_pending.clone(),
            crate::tasks::runtime_handle().expect("tokio runtime"),
        );
        #[cfg(target_arch = "wasm32")]
        let image_ctx = crate::image_runtime::make_image_ctx(
            image_cache.clone(),
            image_pending.clone(),
        );
        Self {
            app,
            dirty: true,
            window: None,
            #[cfg(not(target_arch = "wasm32"))]
            window_title: String::new(),
            safe_area_override: None,
            window_state_override: None,
            renderer: None,
            text_renderer: None,
            image_renderer: None,
            ring_renderer: None,
            line_renderer: None,
            group_renderer: None,
            fill_renderer: None,
            measure_cache: std::rc::Rc::new(std::cell::RefCell::new(
                crate::bridge::MeasureCache::new(),
            )),
            last_frame: Instant::now(),
            last_build: None,
            #[cfg(target_os = "macos")]
            ghost_build: None,
            #[cfg(target_os = "macos")]
            backdrop_views: Default::default(),
            mouse_x: 0.0,
            mouse_y: 0.0,
            pending_focus_once: None,
            hovered_id: None,
            pressed_id: None,
            last_cursor: None,
            last_ime_area: None,
            // Android は出していない状態から始める (起動時に出さないので)。
            last_ime_allowed: !cfg!(target_os = "android"),
            focused_id: None,
            warned_unrouted_input: std::collections::HashSet::new(),
            managed: Vec::new(),
            actions: Vec::new(),
            last_viewport_w: 0.0,
            last_viewport_h: 0.0,
            primary_input: PrimaryInput::None,
            active_touches: std::collections::HashMap::new(),
            touch_drag: None,
            file_drag: None,
            pinch: None,
            trackpad_pinch: None,
            clicks: sabitori_input::ClickCounter::new(),
            last_click_id: None,
            wheel_latch: crate::scroll_sync::WheelLatch::new(),
            scroll_states: std::collections::HashMap::new(),
            bars: crate::runtime_shared::Bars::default(),
            modifiers: Modifiers::default(),
            tooltip_state: sabitori_widgets::TooltipState::new(),
            ask_dialog: sabitori_widgets::AskDialogState::new(),
            drag_manager: sabitori_widgets::DragManager::new(),
            style_animator: sabitori_widgets::StyleAnimator::new(),
            presence_animator: sabitori_widgets::PresenceAnimator::new(),
            image_cache,
            image_pending,
            image_ctx,
            atlas_recover_pending: false,
            relayout_pending: false,
            relayout_streak: 0,
            parked: false,
            keyboard_gate: Default::default(),
            overflow_debug: crate::overflow_debug::OverflowDebug::from_env(),
            mistakes: Default::default(),
            fonts_applied: 0,
            occluded: false,
            #[cfg(not(target_arch = "wasm32"))]
            shooter: crate::screenshot::Shooter::from_env(),
            #[cfg(not(target_arch = "wasm32"))]
            a11y: None,
            extras: std::collections::HashMap::new(),
            text_layouts: Vec::new(),
            selection: None,
            selecting: false,
            field_drag: None,
            selection_snapshot: None,
            selection_handles: false,
            selection_redraw: false,
            deferred_click: None,
            window_gesture: None,
            window_action: None,
            #[cfg(target_os = "macos")]
            window_resize: None,
            last_capture: UiCapture::default(),
            closed: false,
            #[cfg(not(target_arch = "wasm32"))]
            position_hint: None,
            scene: None,
        }
    }

    /// Build this frame's element trees for a `w` × `h` logical viewport,
    /// measuring text through `measurer`.
    ///
    /// This is the whole per-frame pipeline **except** the GPU: assemble the
    /// [`ViewContext`] from the current input / scroll / drag state, call the
    /// app's `view`, run the presence and style animators over the result,
    /// patch in managed scroll offsets, lay it out, feed the measured scroll
    /// extents back, apply the app's scroll intents, and build the overlay
    /// tree the same way.
    ///
    /// Splitting it out keeps the frame's *logic* reachable without a window or
    /// a `wgpu` device — the render path calls it with a `TextRenderer`-backed
    /// measurer, and tests call it with a stub one.
    pub(crate) fn build_frame(
        &mut self,
        w: f32,
        h: f32,
        measurer: &dyn sabitori_core::build::TextMeasure,
    ) -> FrameBuild {
        // 窓の縁の持ち手の当たり判定に使う (論理 px)
        self.last_viewport_w = w;
        self.last_viewport_h = h;
        // ファイル選択の結果を、`view()` を呼ぶ**前**に配る (#77)。
        //
        // ダイアログの完了は OS / ブラウザ起点で、フレームとも時間とも同期
        // しない。`advance` (時間) ではなくここ (フレーム) に置くのは、
        // `Harness::frame()` が通るのがこちらだから — 向こうに置くと、
        // テストが `tick` を書かない限り結果が永遠に届かない。
        for (key, result) in crate::files::take_results() {
            self.app.on_files_picked(&key, result);
            self.dirty = true;
        }
        // ダイアログの答えも同じ理由でここ。窓の中に描いた方の答えも同じ口へ。
        for (key, answer) in crate::dialog::take_results() {
            self.app.on_dialog_answered(&key, answer);
            self.dirty = true;
        }
        for (key, button) in self.ask_dialog.take_answers() {
            self.app.on_dialog_answered(&key, crate::dialog::Answer::Button(button));
            self.dirty = true;
        }
        // 窓の中に描く問いを引き取る (答えの中でまた聞いたものも、ここで拾える)。
        crate::dialog::set_native(self.app.native_dialogs());
        for (key, ask) in crate::dialog::take_drawn() {
            self.ask_dialog.ask(key, ask);
            self.dirty = true;
        }

        // 終わった非同期タスクの結果を当てる (#64)。ハンドルを 1 つ複製して
        // からアプリの借用を切る — `&self.app.tasks()` を握ったままでは
        // `&mut self.app` を渡せない。
        if let Some(tasks) = self.app.tasks().cloned() {
            for apply in tasks.drain() {
                apply(&mut self.app);
                self.dirty = true;
            }
        }

        // アプリが主張するフォーカスを、 `view()` を呼ぶ**前**に当てる (#28)。
        // こうしておくと、 掴んだその同じフレームの `ctx.focused` にもう出て
        // いる — ポップアップが開いた最初の描画からフォーカス枠が光る。
        self.apply_desired_focus();

        // 差分ずらし（scroll anchoring）は `view()` の**前**に当てる。`on_build` で
        // 知った高さの変化を、次の 1 枚で打ち消すため（`scroll_shifts` の doc）。
        for shift in self.app.scroll_shifts() {
            if let Some(sv) = self.scroll_states.get_mut(&shift.id) {
                sv.shift_y(shift.dy);
                self.dirty = true;
            }
        }

        // Build scroll info for ViewContext
        let scroll_info: std::collections::HashMap<String, sabitori_core::ScrollInfo> =
            self.scroll_states
                .iter()
                .map(|(id, sv)| {
                    (
                        id.clone(),
                        sabitori_core::ScrollInfo {
                            scroll_x: sv.scroll_x.value(),
                            scroll_y: sv.scroll_y.value(),
                            viewport_width: sv.viewport_width,
                            viewport_height: sv.viewport_height,
                            content_width: sv.content_width,
                            content_height: sv.content_height,
                        },
                    )
                })
                .collect();

        let tooltip_info = self.tooltip_state.info().map(|(text, x, y)| {
            sabitori_core::TooltipInfo { text, x, y }
        });

        let drag_info = if let Some((data, source_id)) = self.drag_manager.drag_info() {
            let over = self.last_build.as_ref().and_then(|build| {
                let pt = sabitori_core::Point::new(self.mouse_x, self.mouse_y);
                build.hit_regions.iter()
                    .find(|r| r.drop_zone && r.rect.contains(pt))
                    .and_then(|r| r.id.clone())
            });
            Some(sabitori_core::DragInfo { data, source_id, over_drop_zone: over })
        } else if self.file_drag.is_some() {
            Some(sabitori_core::DragInfo {
                data: sabitori_core::FILE_DRAG.to_string(),
                source_id: None,
                over_drop_zone: self.file_drag_zone(),
            })
        } else {
            None
        };

        // Drop all completed fetches into the cache before the
        // view reads from it, so ready images are visible the same
        // frame they finish.
        crate::image_runtime::drain_pending(
            &self.image_cache,
            &self.image_pending,
        );

        // Per-px monospace advance for the active `.mono()` face, so
        // terminal/code grids can tile exactly (see ViewContext::mono_advance).
        let mono_advance = measurer
            .measure("0000000000", 100.0, false, true, None, None, None, sabitori_core::Typography::default())
            .size
            .width
            / 1000.0;
        let ctx = ViewContext {
            width: w,
            height: h,
            safe_area: self
                .safe_area_override
                .or_else(|| self.window.as_ref().map(|win| sabitori_window::safe_area(win)))
                .unwrap_or_default(),
            window_controls: self.window_controls(),
            window_state: self.window_state(),
            hovered: self.hovered_id.clone(),
            focused: self.focused_id.clone(),
            mouse_x: self.mouse_x,
            mouse_y: self.mouse_y,
            shift_held: self.modifiers.shift,
            cmd_held: self.modifiers.meta,
            scroll_states: scroll_info.clone(),
            tooltip: tooltip_info,
            drag: drag_info,
            // 抱えているテクスチャの量。長時間起動の調べ物に要る (#47)。
            textures: self
                .image_renderer
                .as_ref()
                .map(|r| r.texture_stats())
                .unwrap_or_default(),
            theme: self.app.theme(),
            presence: self.presence_animator.all_progress(),
            images: Some(self.image_ctx.clone()),
            scale_factor: self.renderer.as_ref().map_or(1.0, |r| r.scale_factor),
            mono_advance,
            // 実フォント計測をアプリに渡す。 これが無いとキャレット位置を
            // 計算する手段が無く、 等幅以外のテキスト欄にカーソルを置けない
            // (issue #15)。
            measurer: Some(measurer),
            managed: Default::default(),
            actions: Default::default(),
            text_selection: self.selection_snapshot.clone(),
            checks: crate::mistakes::MistakeLog::checks::<A>(),
        };
        // Build main UI tree.
        // `hot_reload::call` はホットリロードの境界 (feature off なら素の呼び出し)。
        // `view` 以下で差し替わったコードは次のフレームから効き、`self` に載っている
        // 状態はそのまま残る。
        let mut root = crate::hot_reload::call(|| self.app.view(&ctx));
        // 幅の区分ごとの上書き (`.at(..)`) を先に畳む。以下はすべて畳んだ後の木を見る (#97)。
        sabitori_core::element::apply_size_rules(&mut root, w);

        // Apply presence (mount/unmount) animations
        self.presence_animator.update_presence(&root);
        self.presence_animator.apply(&mut root);

        // `theme_tint` の hover / active にテーマの塗りを、色を書いていない文字に
        // テーマの色を入れる。animator と畳み込みがどちらも読むので、その前。
        sabitori_core::element::resolve_theme_tints(&mut root, &ctx.theme);
        sabitori_core::element::resolve_text_colors(&mut root, &ctx.theme);

        // Apply hover/active styles and spring transitions:
        // 1. Elements WITH transitions → use StyleAnimator (smooth spring)
        // 2. それ以外、および animator が扱わないフィールド → 即時に畳む
        self.style_animator.update(&root, &self.hovered_id, &self.pressed_id);
        self.style_animator.apply(&mut root);
        sabitori_core::element::apply_state_styles(&mut root, &self.hovered_id, &self.pressed_id);

        // Patch scroll offsets from managed state + register new scroll containers
        crate::scroll_sync::patch_scroll_offsets(&mut root, &mut self.scroll_states);
        // 指が乗っている／掴んでいる帯の色。状態はランタイムが持ち、色は
        // 要素が持っているので、**組む前に**当てる。
        crate::scroll_sync::paint_bar_state(&mut root, self.bars.held(), self.bars.hover());
        // Off-screen positions the app asked for (scroll-to-element). Empty set =
        // the probing branch is skipped entirely, so apps that never ask pay nothing.
        let probes: std::collections::HashSet<String> = self.app.build_probes().into_iter().collect();
        let build_result = if probes.is_empty() {
            build_tree_measured(&root, w, h, measurer)
        } else {
            sabitori_core::build::build_tree_measured_probed(&root, w, h, measurer, &probes)
        };

        // Feed back measured scroll extents to managed state (both axes).
        crate::scroll_sync::apply_scroll_measures(&build_result, &mut self.scroll_states);

        // Apply programmatic scroll requests after content_height is known
        for intent in self.app.scroll_intents() {
            if let Some(sv) = self.scroll_states.get_mut(&intent.id) {
                // 指定した軸だけ動かす。片方を 0 で埋めると、縦を指定しただけで
                // 横が左端へ飛ぶ (ガント表で毎回見出しへ戻される)。
                sv.smooth_scroll_to_xy(
                    intent.x.unwrap_or_else(|| sv.scroll_x.target()),
                    intent.y.unwrap_or_else(|| sv.scroll_y.target()),
                );
            }
        }
        // 登録済みテキスト欄からのスクロール要求 — キャレットが箱の外に出たら
        // 追いかける。 アプリが `scroll_intents` を書く必要は無い。
        for (_, target) in &self.managed {
            if let Some(field) = target.as_any().downcast_ref::<TextInputState>()
                && let Some((sid, y)) = field.take_scroll_request()
                    && let Some(sv) = self.scroll_states.get_mut(&sid) {
                        sv.smooth_scroll_to(y);
                    }
        }

        // Build overlay tree separately (if any)
        // Merge tooltip and drag ghost into the overlay if active
        let app_overlay = crate::hot_reload::call(|| self.app.overlay_view(&ctx)).map(|mut el| {
            sabitori_core::element::apply_size_rules(&mut el, w);
            el
        });

        // 窓の中に描く確かめのダイアログ ([`crate::dialog::ask`])。アプリの重ね物より
        // 上に重ねる。ばねとボタンを登録するので、引き取り (下) より前に組む。
        let ask_style = self.app.ask_dialog_style(&ctx);
        let ask_element = sabitori_widgets::ask_dialog(&ctx, ASK_DIALOG_ID, &self.ask_dialog, &ask_style);

        // ドラッグの絵 (下) は見ない — つかんだ行をそのまま描き直すので、id が重なるのが普通。
        let shown: Vec<&Element> =
            [Some(&root), app_overlay.as_ref(), ask_element.as_ref()].into_iter().flatten().collect();
        self.mistakes.note(&ctx.checks, &shown);

        // `view()` / `overlay_view()` の中でウィジェットが登録したものを引き取る。
        // 以後の入力配信・tick・フォーカス反映はランタイムが持つので、 アプリ側に
        // 書くことは何も無い (`sabitori_core::Managed` の doc を参照)。
        self.adopt_managed(ctx.take_managed());
        self.actions = ctx.take_actions();
        let tooltip_element = self.tooltip_state.info().map(|(text, tx, ty)| {
            // 色はアプリのテーマから (明るいテーマなら明るい札になる)。
            sabitori_core::tooltip_popup(
                &text, tx, ty, w, h,
                ctx.theme.elevated.with_alpha(0.95),
                ctx.theme.text_primary,
                ctx.theme.border.with_alpha(0.8),
            )
        });
        let drag_ghost_element = if self.drag_manager.is_active() {
            self.app.drag_ghost(&ctx)
        } else {
            None
        };
        // 窓の外へ持ち出すときは、この絵をそのまま OS のドラッグの絵にする
        // ([`Self::snapshot_ghost`])。描く物と同じく、窓いっぱいの箱の中に組む
        #[cfg(target_os = "macos")]
        {
            self.ghost_build = if drag_ghost_element.is_some() {
                self.app.drag_ghost(&ctx).map(|ghost| {
                    let mut wrap = sabitori_core::div()
                        .w(sabitori_core::Dimension::Px(w))
                        .h(sabitori_core::Dimension::Px(h))
                        .child(ghost);
                    sabitori_core::element::resolve_text_colors(&mut wrap, &ctx.theme);
                    (build_tree_measured(&wrap, w, h, measurer), ctx.mouse_x, ctx.mouse_y)
                })
            } else {
                None
            };
        }
        // Collect all overlay parts
        let mut overlay_parts: Vec<Element> = Vec::new();
        if let Some(el) = app_overlay { overlay_parts.push(el); }
        if let Some(el) = ask_element { overlay_parts.push(el); }
        if let Some(el) = tooltip_element { overlay_parts.push(el); }
        if let Some(el) = drag_ghost_element { overlay_parts.push(el); }
        // 常に full-viewport コンテナで包む。単一 overlay をそのまま root にすると
        // `.absolute()`(tooltip/drag ghost)の mt/ml が解決する親を失い左上に潰れる
        // （複数時だけ包んでいたので tooltip 単独表示で位置がバグっていた）。
        let overlay_element = if overlay_parts.is_empty() {
            None
        } else {
            Some(sabitori_core::div()
                .w(sabitori_core::Dimension::Px(w))
                .h(sabitori_core::Dimension::Px(h))
                .children(overlay_parts))
        };
        let overlay_build = overlay_element.map(|mut el| {
            sabitori_core::element::resolve_text_colors(&mut el, &ctx.theme);
            // Overlay trees also participate in managed scroll: register their
            // `.scroll(id)` containers so wheel/touch routing (which consults
            // the merged build with overlay hits prepended) can scroll modal
            // lists AND let a full-screen scrim absorb scroll (background lock).
            // Without this, overlay scroll containers are never in scroll_states,
            // so route_wheel falls through to the base tree behind the modal.
            crate::scroll_sync::patch_scroll_offsets(&mut el, &mut self.scroll_states);
            let built = build_tree_measured(&el, w, h, measurer);
            crate::scroll_sync::apply_scroll_measures(&built, &mut self.scroll_states);
            built
        });

        // `view()` が見た大きさと測れた大きさが違えば、もう 1 枚組む (#99)。
        // 揺れ続ける木で描き続けないよう、続けては MAX_RELAYOUT_STREAK 回まで。
        let moved = crate::scroll_sync::measures_moved(&scroll_info, &self.scroll_states);
        if moved && self.relayout_streak < crate::scroll_sync::MAX_RELAYOUT_STREAK {
            self.relayout_streak += 1;
            self.relayout_pending = true;
        } else {
            if !moved {
                self.relayout_streak = 0;
            }
            self.relayout_pending = false;
        }

        FrameBuild { build_result, overlay_build }
    }

    /// 最後に描いたドラッグのゴーストだけを、画面と同じ描き方で画像にする (窓の外へ持ち出す
    /// ドラッグの絵)。ゴーストが無い・描けなければ `None`。
    #[cfg(target_os = "macos")]
    fn snapshot_ghost(&mut self) -> Option<crate::macos_drag::DragOutImage> {
        let (build, mouse_x, mouse_y) = self.ghost_build.take()?;
        let mut tr = self.text_renderer.take()?;
        // `tr` は取り出したので、どの道でも戻すこと (戻さないと次の枚から描けない)
        let shot = match self.renderer.as_mut() {
            Some(renderer) => {
                let mut lists: Vec<(&sabitori_core::render_list::RenderList, bool)> =
                    vec![(&build.render_list, false)];
                lists.extend(build.layer_lists.iter().map(|(_, l)| (l, false)));
                lists.push((&build.overlay_list, false));
                let mut frame = OrderedFrame::extract(&lists, &mut tr);
                let device = renderer.device.clone();
                let queue = renderer.queue.clone();
                let mut r = UiRenderers {
                    images: self.image_renderer.as_mut(),
                    rings: self.ring_renderer.as_mut(),
                    lines: self.line_renderer.as_mut(),
                    text: &mut tr,
                    groups: self.group_renderer.as_mut(),
                    fills: self.fill_renderer.as_mut(),
                };
                frame.upload(renderer, &mut r, &device, &queue);
                renderer
                    .render_offscreen(|pass, gpu| frame.draw(gpu, &r, pass))
                    .map(|shot| (shot, renderer.surface_config.format.is_srgb(), renderer.scale_factor))
            }
            None => None,
        };
        self.text_renderer = Some(tr);
        // 次の枚は描く物を上げ直すので、ここで上げた物は残らない
        self.dirty = true;
        let (shot, srgb, scale) = shot?;
        crate::macos_drag::drag_out_image(&shot.rgba, shot.width, shot.height, srgb, scale, (mouse_x, mouse_y))
    }

    /// Record the build this frame was drawn from and hand it to the app in the
    /// same step.
    ///
    /// The app gets it so it can look elements up by id (hit-region rects)
    /// without re-deriving layout — scroll-to-element, floating panels pinned to
    /// a widget, and the like.
    ///
    /// Storing and notifying are deliberately one operation. They used to be
    /// two, and `run_declarative` did the first without ever doing the second
    /// ([#57](https://github.com/Mutafika/sabitori/issues/57)) — so every
    /// declarative app was rendered from a build it was never told about, and
    /// `hit_regions` was unreachable. Keeping this the only writer of
    /// `last_build` makes that pairing impossible to get wrong again.
    /// [`crate::fonts::add`] で積まれたフォントを組版に入れる。
    ///
    /// **レンダラが立つまでは積んだまま待つ。** wasm はレンダラの初期化が
    /// 非同期なので、起動直後に積まれたフォントをここで捨てると
    /// 「たまに絵文字が出ない」になる。
    fn apply_pending_fonts(&mut self) {
        if self.text_renderer.is_none() {
            return;
        }
        let pending = crate::fonts::since(self.fonts_applied);
        if pending.is_empty() {
            return;
        }
        self.fonts_applied += pending.len();
        if let Some(tr) = self.text_renderer.as_mut() {
            for data in pending {
                tr.load_font(data);
            }
        }
        // 幅は face で変わる。**測り直さないと、新しい face で描いた文字が
        // 古い幅の箱に入る** (行が重なる / はみ出す)。
        self.measure_cache.borrow_mut().clear();
        self.dirty = true;
    }

    /// 今フレームのツリーを支援技術へ送る。
    ///
    /// **スクリーンリーダが起きていなければ何も起きない** — `update` の中で
    /// 変換ごと省かれるので、ふつうの起動で費用はほぼゼロ。
    #[cfg(not(target_arch = "wasm32"))]
    fn push_a11y_tree(&mut self) {
        let (Some(build), Some(window)) = (self.last_build.as_ref(), self.window.as_ref()) else {
            return;
        };
        let scale = window.scale_factor() as f32;
        let title = self.app.title().to_string();
        let focused = self.focused_id.clone();
        if let Some(a11y) = self.a11y.as_mut() {
            a11y.update(build, &title, focused.as_deref(), scale);
        }
    }

    /// 支援技術から来た操作をアプリへ流す。
    ///
    /// **ふつうのクリック・フォーカスと同じ道を通す** — 別扱いにすると、
    /// マウスでは動くのに読み上げからは動かない (あるいはその逆) が生まれる。
    #[cfg(not(target_arch = "wasm32"))]
    fn pump_a11y_requests(&mut self) {
        let requests = match self.a11y.as_mut() {
            Some(a11y) => a11y.take_requests(),
            None => return,
        };
        for request in requests {
            match request {
                crate::a11y::Request::Click(id) => {
                    let rect = self
                        .last_build
                        .as_ref()
                        .and_then(|b| b.region_rect(&id))
                        .unwrap_or(sabitori_core::Rect::new(0.0, 0.0, 0.0, 0.0));
                    let (x, y) = (
                        rect.origin.x + rect.size.width / 2.0,
                        rect.origin.y + rect.size.height / 2.0,
                    );
                    self.dispatch_click(Some(&id), 1, x, y);
                }
                crate::a11y::Request::Focus(id) => {
                    self.focused_id = Some(id);
                }
            }
            self.dirty = true;
        }
    }

    pub(crate) fn commit_build(&mut self, build: BuildResult) {
        self.last_build = Some(build);
        #[cfg(not(target_arch = "wasm32"))]
        self.push_a11y_tree();
        // `last_build` was just assigned, so the app always sees this frame.
        if let Some(ref build) = self.last_build {
            self.app.on_build(build);
        }
        // `wants_pointer` は「いまのマウス位置の下に UI があるか」なので、
        // マウスが動かなくても**ツリーが変われば答えが変わる**。 パネルを
        // 閉じた瞬間がそれ。 ランタイムは毎 tick 押し直していたが、
        // Harness にはその経路が無く、 消費側は古い答えを見ていた (#28 と
        // 同じ形の穴)。 コミット直後に押し直せば 3 経路すべてが揃う。
        self.push_ui_capture();
    }

    /// `WindowEvent::KeyboardInput` の本体を winit から剥がしたもの。 `chars` は
    /// `keymap::char_inputs` が解決済みの文字（解放時は空）。
    ///
    /// 押下・解放の**両方**で呼ばれ、`KeyInput` もその両方を発行する。押下だけを
    /// 配っていた頃は、⇧の押下は届くのに解放が来ないので、アプリ側で「押しっぱなし」
    /// を保持すると二度と落ちなかった（⇧+ドラッグ = 選択に足す、のような修飾つき
    /// 操作が書けない）。副作用は `if pressed` の中に閉じてある。
    /// 主ボタン押下の処理本体。 winit の match から切り出してある。
    ///
    /// 切り出しは [`crate::testing`] のためでもある — ヘッドレスでクリックを
    /// 流せないと、 消費側は自分のアプリに回帰テストを書けない (issue #19)。
    /// 座標は呼び出し前に `mouse_x` / `mouse_y` へ入れておくこと。
    /// **テキスト欄にフォーカスがあるのに、 打った文字を誰も受け取らなかった**
    /// ときに一度だけ警告する。
    ///
    /// これは設定ミスであって、 正常な状態ではない。 `text_input(..)` を `view()`
    /// に置いてクリックすると、 フォーカスは入るし枠も光る。 でも
    /// [`DeclarativeApp::on_focused_input`] を実装していないと、 **打った文字は
    /// どこにも行かない**。 既定実装が `false` を返すだけなので、 コンパイルは
    /// 通り、 パニックもせず、 ただ何も起きない。 0.4.0 が潰してきたのと同じ
    /// 形の失敗が、 いちばんよく使うウィジェットに残っていた。
    ///
    /// 構造で防げれば一番いいが、 文字の行き先はアプリの状態なので、 ランタイム
    /// からは代わりに書き込めない。 せめて**黙って落ちるのをやめる**。
    ///
    /// 判定は `Role::TextInput` / `Role::TextArea` を名乗る要素にフォーカスが
    /// ある場合だけ。 フォーカスできるボタンが打鍵を無視するのは正常なので、
    /// そこでは鳴らさない。 id ごとに 1 回。
    fn warn_if_typing_went_nowhere(&mut self) {
        let Some(id) = self.focused_id.clone() else { return };
        let Some(build) = self.last_build.as_ref() else { return };
        let is_text_field = build.hit_regions.iter().any(|r| {
            r.id.as_deref() == Some(id.as_str())
                && matches!(
                    r.role,
                    Some(sabitori_core::element::Role::TextInput)
                        | Some(sabitori_core::element::Role::TextArea)
                )
        });
        if !is_text_field || !self.warned_unrouted_input.insert(id.clone()) {
            return;
        }
        log::warn!(
            "sabitori: テキスト欄 `{id}` にフォーカスがあるのに、 打った文字を \
             誰も受け取っていない。 `DeclarativeApp::on_focused_input` を実装して \
             `{id}` を状態へ繋ぐこと:\n\
             \n\
             \x20   fn on_focused_input(&mut self, id: &str, e: &InputEvent) -> bool {{\n\
             \x20       match id {{ \"{id}\" => self.field.on_focused_input(e), _ => false }}\n\
             \x20   }}\n"
        );
    }

    /// `view()` が登録したものを引き取り、 **フォーカス状態をその場で反映する**。
    ///
    /// 反映をここでやるのは、 「フォーカスが変わった」 と 「ツリーが組み直された」
    /// のどちらが先でも、 描画に使うフレームでは必ず一致させたいから。
    /// アプリが `state.focused = true` を書く必要は無い。
    pub(crate) fn adopt_managed(
        &mut self,
        managed: Vec<(String, std::rc::Rc<dyn sabitori_core::Managed>)>,
    ) {
        for (id, target) in &managed {
            if let Some(field) = target.as_any().downcast_ref::<TextInputState>() {
                field.set_focused(self.focused_id.as_deref() == Some(id.as_str()));
                // 折り返し幅は「欄が実際に何 px だったか」で決まるが、 それは
                // レイアウトが終わるまで分からない。 前フレームの実測を渡して
                // おき、 次の `view()` がそれで折り返す。 幅が変わった最初の
                // 1 フレームだけ古い幅で折り返し、 次で追いつく。
                if let Some(rect) = self.last_build.as_ref().and_then(|b| b.region_rect(id)) {
                    field.set_measured_width(rect.size.width);
                }
            }
        }
        self.managed = managed;
    }

    /// フォーカス中の登録済みテキスト欄から、 IME 変換候補を出す矩形を作る。
    ///
    /// これを返さないと winit は候補位置をウィンドウ原点のままにするので、
    /// **日本語の変換候補が画面の左上に出る**。 0.4.0 より前はアプリが
    /// `ime_cursor_area` を実装して自分で計算する必要があり、 書かなければ
    /// 黙って左上に出ていた。
    ///
    /// 欄の矩形は `hit_regions` にあり、 キャレットの x は表示文字列を実フォントで
    /// 測れば出る。 材料はランタイムが全部持っているので、 アプリに書かせる理由が無い。
    fn managed_ime_area(&self) -> Option<(f32, f32, f32, f32)> {
        let id = self.focused_id.as_deref()?;
        let field = self.managed_text_field(id)?;
        let build = self.last_build.as_ref()?;
        let rect = build.region_rect(id)?;
        // キャレットの欄内オフセットは `text_input` が描くときに実フォントで
        // 測って書き込んである。 ここは画面座標を足すだけ。
        let (dx, caret_h) = field.caret_offset();
        Some((rect.origin.x + dx, rect.origin.y, 1.0, caret_h.max(1.0)))
    }

    /// `id` に結びついたクリック処理を走らせる。 あれば `true`。
    ///
    /// `Element::click(ctx, id, f)` で登録されたもの。 id とハンドラが同じ
    /// 呼び出しで書かれているので、 **文字列の食い違いが起こらない**。
    pub(crate) fn run_action(&mut self, id: &str) -> bool {
        // `self.app` を可変で貸すあいだ `self.actions` を借りたままにできないので、
        // Rc を 1 つ複製して外に出す。
        let action = self
            .actions
            .iter()
            .find(|(aid, _)| aid == id)
            .map(|(_, a)| a.clone());
        match action {
            Some(action) => {
                action(&mut self.app as &mut dyn std::any::Any);
                true
            }
            None => false,
        }
    }

    /// 登録済みのテキスト欄をフォーカス id で引く。
    fn managed_text_field(&self, id: &str) -> Option<&TextInputState> {
        self.managed
            .iter()
            .find(|(mid, _)| mid == id)
            .and_then(|(_, t)| t.as_any().downcast_ref::<TextInputState>())
    }

    /// フォーカス中の欄が伏字 (パスワード) か。
    ///
    /// IME を止めるかの判定に使う。焦点が欄に無ければ `false`。
    fn focused_field_is_secure(&self) -> bool {
        self.focused_id
            .as_deref()
            .and_then(|id| self.managed_text_field(id))
            .is_some_and(|f| f.is_secure())
    }

    /// 他のアプリに打鍵を見せたくないか — 伏字の欄に焦点があり、窓が前にいる。
    ///
    /// 窓が後ろに回ったら `false`。OS の「セキュアな入力」を立てたままにすると、
    /// 他のアプリの打鍵の監視まで止まったままになる ([`crate::macos_secure_input`])。
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn wants_secure_input(&self) -> bool {
        self.focused_field_is_secure() && self.window.as_ref().is_some_and(|w| w.has_focus())
    }

    /// フォーカス中の要素が登録済みなら、 そこへイベントを流す。 消費したら `true`。
    ///
    /// **アプリの `on_focused_input` より先**に見る。 登録されている欄は
    /// ランタイムの持ち物で、 アプリが二重に処理する余地を作らないため。
    pub(crate) fn route_to_managed(&mut self, event: &InputEvent) -> bool {
        let Some(id) = self.focused_id.clone() else { return false };
        if let Some(field) = self.managed_text_field(&id) {
            return field.handle_input(event);
        }
        // ショートカットを押して登録する欄 (待ち受けの間はキーを全部受ける)。
        if let Some(field) = self
            .managed
            .iter()
            .find(|(mid, _)| *mid == id)
            .and_then(|(_, t)| t.as_any().downcast_ref::<sabitori_widgets::ShortcutFieldState>())
        {
            return field.handle_input(event);
        }
        false
    }

    /// 見つけた書き間違い ([`crate::testing::Harness::mistakes`])。
    pub(crate) fn mistakes(&self) -> &[String] {
        self.mistakes.found()
    }

    /// 打鍵が行き場を失ったテキスト欄の id。 テストから配線漏れを assert する
    /// ための口 ([`crate::testing::Harness::unrouted_text_inputs`])。
    pub(crate) fn unrouted_text_inputs(&self) -> &std::collections::HashSet<String> {
        &self.warned_unrouted_input
    }

    /// 時間を `dt` 秒ぶん進める。 アプリの `tick` と、 ランタイムが持つ
    /// アニメーション状態 (スクロールのばね・慣性、 tooltip の遅延、 ドラッグ、
    /// style / presence) を **1 箇所で**まとめて回す。
    ///
    /// ## なぜ関数に括り出すか
    ///
    /// 以前はこの並びが `about_to_wait` にベタ書きされていた。 そのため
    /// [`testing::Harness`](crate::testing::Harness) には**時間が無く**、
    /// ばねが 1mm も動かなかった。 `scroll_intents()` は `smooth_scroll_to`
    /// (= ばねの目標を置くだけ) なので、 プログラム的スクロールを使うアプリは
    /// **テストすると必ず「動かない」ように見える**。 実機では動くのに。
    ///
    /// tick する対象が増えたときに、 ランタイムだけ更新されて Harness が
    /// 置き去りになるのも防ぐ。
    pub(crate) fn advance(&mut self, dt: f32) {
        self.app.tick(dt);
        // 長押しで文字を選ぶ (#108)。時間で決まるので、指が止まっている間も
        // ここで数える (動かない指からはイベントが来ない)。
        self.check_long_press(dt);
        // `tick` でアプリの状態が変われば、 主張するフォーカスも変わりうる。
        // 描画されるフレームでの反映は `build_frame` 側が持つので、 ここは
        // 「時間が進んだ結果」を拾う分 (lazy_render で描画が止まっていても
        // フォーカスは追随する)。 どちらも同じ 1 実装を呼ぶ (#28)。
        self.apply_desired_focus();
        // 登録済みのウィジェットはランタイムが進める — テキスト欄のキャレット
        // 点滅も、モーダルの開閉のばねも。アプリが `state.tick(dt)` を書く
        // 必要は無い (#75 の 7)。
        //
        // 以前はここで `TextInputState` に降ろしていたので、**テキスト欄だけ**が
        // 進んだ。ばねを持つウィジェットが増えるたびにこの for を増やす形は、
        // 増やし忘れたときに「開きかけで止まる」になる。
        for (_, target) in &self.managed {
            target.advance(dt);
        }
        // ランタイム側のアニメーターは scene_app と同じ 1 実装を通す (#55)。
        crate::runtime_shared::advance_animators(
            &mut self.scroll_states,
            &mut self.tooltip_state,
            &mut self.drag_manager,
            &mut self.style_animator,
            &mut self.presence_animator,
            dt,
        );
        // 別窓の管理スクロールのばね。描き直しは `about_to_wait` がその窓にだけ頼む。
        for extra in self.extras.values_mut() {
            extra.pointer.advance(dt);
        }
    }

    /// ランタイムかアプリのどこかがまだ動いているか。 [`Self::advance`] を
    /// 回し続けるべきかの判定で、 テストの「落ち着くまで待つ」もこれを見る。
    pub(crate) fn is_animating(&self) -> bool {
        self.app.is_animating() || self.runtime_animating()
    }

    /// ランタイムが自分で持っているアニメーションのどれかが動いているか。
    ///
    /// **落ち着く (収束する) ものだけ**をここに入れる — `settle` がこれを見て
    /// 打ち切りを決めるので、 永久に動き続けるもの (キャレット点滅) を混ぜると
    /// 待ち切れなくなる。 そちらは [`Self::caret_blinking`]。
    /// 描くかどうかを決めた材料を見て、食い違いの回数を数え直す (#99)。
    ///
    /// ほかの理由で描いているなら、それは「食い違いだけで描き続けている」の
    /// ではないので 0 に戻す。戻さないと、アニメで幅が変わり続けた後の最後の
    /// 1 枚を組み直せない ([`DrawGate::has_other_reason`])。
    pub(crate) fn note_draw_gate(&mut self, gate: &DrawGate) {
        if gate.has_other_reason() {
            self.relayout_streak = 0;
        }
    }

    pub(crate) fn runtime_animating(&self) -> bool {
        // 判定は scene_app と同じ 1 実装 (#55)。 進める側 (`advance_animators`)
        // と並びが揃っていないと、 進めているのに名乗らないものが出る。
        crate::runtime_shared::animators_running(
            &self.scroll_states,
            &self.tooltip_state,
            &self.drag_manager,
            &self.style_animator,
            &self.presence_animator,
        )
        // 登録済みウィジェットのばね (モーダルの開閉など)。進めるのが
        // `advance` の for なら、名乗るのもここで揃える — 片方だけだと
        // 「進めているのに 1 フレームで描画が止まる」か、その逆になる。
        || self.managed.iter().any(|(_, t)| t.animating())
    }

    /// フォーカス中の登録済みテキスト欄がキャレットを点滅させているか。
    ///
    /// 点滅の位相を進めるのは [`Self::advance`] (ランタイム側) なので、
    /// **アプリには名乗る手段が無い**。 ここで拾わないと、 既定の
    /// `lazy_render` でキャレットの止まったテキスト欄になる (#53)。
    ///
    /// 収束しないので [`Self::is_animating`] には入れない — あちらは
    /// `settle` の打ち切り判定。
    pub(crate) fn caret_blinking(&self) -> bool {
        self.focused_id
            .as_deref()
            .is_some_and(|id| self.managed_text_field(id).is_some())
    }

    /// 右ボタン押下。生イベントを `on_input` へ (押下回数つき)、消費されなければ
    /// 従来どおり `on_right_click(id, x, y)` (空白なら `""`)。
    ///
    /// 以前は `on_right_click` に変換するだけで `PointerPressed { button: Right }`
    /// を出しておらず、解放に至っては arm すら無かった (#58)。中ボタンは届くのに
    /// 右だけ届かないので、右ドラッグ (CAD のオービット、右ボタンパン) が
    /// 書けなかった。`on_input` が `true` を返したら `on_right_click` は鳴らさない
    /// — 右ドラッグを取ったアプリの上でコンテキストメニューが開くのを止める合図。
    pub(crate) fn press_secondary(&mut self) {
        let position = sabitori_core::Point::new(self.mouse_x, self.mouse_y);
        let click_count =
            self.clicks.press_now(position, Some(InputMouseButton::Right), PointerKind::Mouse);
        let consumed = self.app.on_input(&InputEvent::PointerPressed {
            id: MOUSE_POINTER_ID,
            kind: PointerKind::Mouse,
            position,
            button: Some(InputMouseButton::Right),
            modifiers: self.modifiers,
            click_count,
        });
        if consumed {
            return;
        }
        let Some(build) = self.last_build.as_ref() else { return };
        // 空白なら `""`。メニューの幕 (`.right_click_through()`) は飛ばして下を見る。
        let id = crate::runtime_shared::right_click_target(build, position.x, position.y);
        self.app.on_right_click(&id, self.mouse_x, self.mouse_y);
    }

    /// 長押しして動かさずに離した指を、アプリに渡す ([`DeclarativeApp::on_long_press`])。
    /// 宛先は右クリックと同じ解決 (空白なら `""`、メニューの幕は飛ばす)。受けたら `true`。
    fn touch_long_press(&mut self, x: f32, y: f32) -> bool {
        let Some(build) = self.last_build.as_ref() else { return false };
        let id = crate::runtime_shared::right_click_target(build, x, y);
        self.app.on_long_press(&id, x, y)
    }

    /// iPad のマウスのホイール・トラックパッドのスクロール・ホバー
    /// (`ios_pointer` の認識器が拾ったもの) を、デスクトップの `MouseWheel` /
    /// `CursorMoved` と同じ道で配る。
    #[cfg(target_os = "ios")]
    fn ios_pointer_event(&mut self, ev: crate::ios_pointer::PointerEvent) {
        use crate::ios_pointer::PointerEvent;
        // 指が主導権を持っている間は見送る (デスクトップと同じ門)。
        if self.primary_input == PrimaryInput::Touch {
            return;
        }
        // 修飾キーは、winit が iOS では知らせてこないので、UIKit がそのとき見た物を
        // 今の状態とする (デスクトップの `ModifiersChanged` の代わり)。
        match ev {
            PointerEvent::Scroll { x, y, dx, dy, precise, phase, mods } => {
                self.modifiers = mods;
                // 届け先は 1 ジェスチャの間、始めの位置のまま。デスクトップなら
                // 先に来ている `CursorMoved` の代わり。
                if phase == sabitori_input::WheelPhase::Started {
                    self.pointer_moved_to(x, y);
                }
                self.wheel(dx, dy, precise, phase);
            }
            PointerEvent::Hover { x, y, mods } => {
                self.modifiers = mods;
                self.pointer_moved_to(x, y);
            }
        }
    }

    /// iPad のマウス・トラックパッドが押したタッチなら、指ではなくデスクトップの
    /// マウスの道 (`MouseInput` / `CursorMoved` の腕と同じ呼び出し) で配って `true`。
    /// 押したまま動かせば選択、右ボタンは右クリック。どれがマウスかは
    /// `ios_pointer` の見張りが、winit より先にタッチを見て覚えている。
    #[cfg(target_os = "ios")]
    fn ios_mouse_touch(&mut self, phase: winit::event::TouchPhase, touch_id: u64, x: f32, y: f32) -> bool {
        use crate::ios_pointer::Button;
        use winit::event::TouchPhase;
        /// 押した所からこれ以上動かずに離したらクリック (キーボードを出す判断に使う)。
        const CLICK_SLOP: f32 = 6.0;
        let Some(button) = crate::ios_pointer::pointer_touch(touch_id) else { return false };
        match phase {
            TouchPhase::Started => {
                // 指が主導権を持っている間に来たら、指の 1 本として扱う
                // (デスクトップの押下も `PrimaryInput::Touch` の間は見送る)。
                if self.primary_input == PrimaryInput::Touch {
                    crate::ios_pointer::forget(touch_id);
                    return false;
                }
                crate::ios_pointer::pressed_at(touch_id, x, y);
                self.pointer_moved_to(x, y);
                match button {
                    Button::Primary => {
                        if self.primary_input == PrimaryInput::None {
                            self.primary_input = PrimaryInput::Mouse;
                        }
                        self.press_primary();
                    }
                    Button::Secondary => self.press_secondary(),
                }
            }
            TouchPhase::Moved => self.pointer_moved_to(x, y),
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let down_at = crate::ios_pointer::forget(touch_id);
                self.pointer_moved_to(x, y);
                match button {
                    Button::Primary => {
                        if self.primary_input == PrimaryInput::Mouse {
                            self.primary_input = PrimaryInput::None;
                        }
                        self.release_primary();
                        // 文字の欄をクリックしたら、指のタップと同じくキーボードを
                        // 出す (隠し欄が入力を受ける。外付けキーボードの打鍵もそこへ
                        // 来る)。引きずって選んだだけなら出さない。
                        let clicked = phase == TouchPhase::Ended
                            && down_at.is_some_and(|(px, py)| (x - px).hypot(y - py) < CLICK_SLOP);
                        let wants = clicked
                            && self.last_build.as_ref().is_some_and(|b| {
                                crate::runtime_shared::tap_wants_keyboard(b, sabitori_core::Point::new(x, y))
                            });
                        if self.keyboard_gate.on_tap(wants, self.app.ime_allowed())
                            == crate::keyboard_gate::KeyboardAction::Show
                        {
                            crate::ios_keyboard::set_active_for(true, || "click".to_string());
                        }
                    }
                    Button::Secondary => self.release_secondary(),
                }
            }
        }
        true
    }

    /// 中ボタンの押下・解放。アプリへ転送するだけ (CAD系のドラッグパン用途)。#62
    fn middle_button(&mut self, pressed: bool) {
        let position = sabitori_core::Point::new(self.mouse_x, self.mouse_y);
        let button = Some(InputMouseButton::Middle);
        let ev = if pressed {
            InputEvent::PointerPressed {
                id: MOUSE_POINTER_ID,
                kind: PointerKind::Mouse,
                position,
                button,
                modifiers: self.modifiers,
                click_count: self.clicks.press_now(position, button, PointerKind::Mouse),
            }
        } else {
            InputEvent::PointerReleased {
                id: MOUSE_POINTER_ID,
                kind: PointerKind::Mouse,
                position,
                button,
                modifiers: self.modifiers,
            }
        };
        self.app.on_input(&ev);
    }

    /// 右ボタン解放。`on_input` へ転送するだけ (右クリックの意味づけは押下側)。
    pub(crate) fn release_secondary(&mut self) {
        self.app.on_input(&InputEvent::PointerReleased {
            id: MOUSE_POINTER_ID,
            kind: PointerKind::Mouse,
            position: sabitori_core::Point::new(self.mouse_x, self.mouse_y),
            button: Some(InputMouseButton::Right),
            modifiers: self.modifiers,
        });
    }

    /// ホイール 1 イベントの配り方 (#58)。順に:
    ///
    /// 1. `InputEvent::Wheel` を `on_input` へ。`true` ならそこで終わり。
    /// 2. カーソル下で**その向きに動ける**管理コンテナ。内側が端なら外側へ。
    ///    トラックパッドは 1 ジェスチャの間だけ届け先を固定 ([`WheelLatch`])。
    /// 3. どれも動けなければ `on_scroll` / `on_scroll_xy`。
    ///
    /// [`WheelLatch`]: crate::scroll_sync::WheelLatch
    pub(crate) fn wheel(
        &mut self,
        delta_x: f32,
        delta_y: f32,
        precise: bool,
        phase: sabitori_input::WheelPhase,
    ) {
        let position = sabitori_core::Point::new(self.mouse_x, self.mouse_y);
        let consumed = self.app.on_input(&InputEvent::Wheel {
            position,
            delta_x,
            delta_y,
            precise,
            phase,
            modifiers: self.modifiers,
        });
        if consumed {
            return;
        }
        // Shift + 刻みホイールは横へ (#96)。アプリへの生の値は上で渡し済み。
        let (route_x, route_y) = crate::input_router::shift_wheel_sideways(
            delta_x,
            delta_y,
            precise,
            self.modifiers.shift,
        );
        let handled = match self.last_build.as_ref() {
            Some(build) => self.wheel_latch.route(
                build,
                &mut self.scroll_states,
                self.mouse_x,
                self.mouse_y,
                route_x,
                route_y,
                precise,
                phase,
            ),
            None => false,
        };
        if !handled {
            self.app.on_scroll(delta_y);
            self.app.on_scroll_xy(delta_x, delta_y);
        }
    }

    /// クリック 1 回の配り先。`Element::click` の処理 → `on_click(id)` →
    /// 偶数回目で前回と同じ対象なら `on_double_click(id, x, y)`。対象が無い
    /// (空白) ときは `on_click` は鳴らさず、`""` でダブルクリックだけ配る
    /// (`on_right_click` の空白の扱いと同じ)。マウスは押下、タッチはタップ確定
    /// (解放) から呼ばれる。
    fn dispatch_click(&mut self, target: Option<&str>, click_count: u32, x: f32, y: f32) {
        if let Some(id) = target {
            // 窓の操作ボタン (`.window_action(..)`) なら窓に掛ける。クリックそのものは
            // いつも通りアプリへも配る (押されたことを知りたいアプリ用)。
            if let Some(action) = self.window_action_of(id) {
                self.apply_window_action(action);
            }
            // `Element::click` で登録された処理が先。 その後で従来の
            // `on_click(id)` も呼ぶ (併用しても壊れない)。
            self.run_action(id);
            self.app.on_click(id);
        }
        let id = target.unwrap_or("");
        let same_target = self.last_click_id.as_deref() == Some(id);
        // 偶数回目 (2, 4, …)。
        let even = click_count.is_multiple_of(2);
        if even && same_target {
            self.app.on_double_click(id, x, y);
        }
        self.last_click_id = Some(id.to_owned());
    }

    pub(crate) fn press_primary(&mut self) {
        // 前の押下の離しが来なかった (窓の外で離した等) なら、待っていたクリックは捨てる。
        self.deferred_click = None;
        // 窓の縁の持ち手が一番先 (OS の縁と同じく、下の部品より手前)。押下は窓が
        // 引き取り、アプリにも要素にも渡さない。
        if let Some(edge) = self.resize_edge_at(self.mouse_x, self.mouse_y) {
            self.window_gesture = Some(WindowGesture::Resize(edge));
            return;
        }
        // ★帯が一番先。帯は中身の上に重なっているので、後ろへ渡すと**掴んだだけで
        // 下の物が押される**（一覧なら絵が選ばれ、行の並びならその行が開く）。
        if self.bars.press(
            self.last_build.as_ref(),
            &mut self.scroll_states,
            self.mouse_x,
            self.mouse_y,
        ) {
            self.dirty = true;
            return;
        }
        let position = sabitori_core::Point::new(self.mouse_x, self.mouse_y);
        let click_count =
            self.clicks.press_now(position, Some(InputMouseButton::Left), PointerKind::Mouse);
        // 窓のつかみどころ (`.window_drag()`) の空いた所なら、押下は窓が引き取る。
        // アプリにも要素にも渡さない — OS のタイトルバーと同じ。渡すと、窓を
        // ドラッグしている間は OS が離しまで飲み込むので、押下だけが届いて離しが
        // 来ない形になる。
        if self.window_drag_at(self.mouse_x, self.mouse_y) {
            self.window_gesture = Some(if click_count == 2 {
                WindowGesture::DoubleClick
            } else {
                WindowGesture::Drag
            });
            return;
        }
        // マウス押下もタッチ同様 InputEvent::Pointer* としてアプリへ転送する
        // （キャンバスのドラッグパン等が押下状態を観測できるように）。#62
        self.app.on_input(&InputEvent::PointerPressed {
            id: MOUSE_POINTER_ID,
            kind: PointerKind::Mouse,
            position,
            button: Some(InputMouseButton::Left),
            modifiers: self.modifiers,
            click_count,
        });
        // 押下中の要素を覚える。 次のフレームの `apply_state_styles` が
        // ここから `active_style` を畳む (#3)。 hover と同じ引き方だが、
        // 押下対象は `clickable`（= id 付き）で見る — `.active()` は
        // hover_style を持たない要素にも書けるため。
        self.pressed_id = self.hit_id_at(self.mouse_x, self.mouse_y);
        if self.last_build.is_some() {
            let pt = sabitori_core::Point::new(self.mouse_x, self.mouse_y);
            // 確かめのダイアログ ([`crate::dialog::ask`]) の上の押下では焦点を
            // 外さない。閉じた後、下の欄にそのまま打ち続けられるように (OS の窓と同じ)。
            // 押したボタンで閉じるので、押す前に見ておく。
            let keep_focus = self.ask_dialog.is_open();
            let hit = self.last_build.as_ref().and_then(|b| crate::runtime_shared::press_hit(b, pt));
            let focus_set = self.press_focus(hit.as_ref(), pt);
            // テキスト欄を押したなら、離すまでのドラッグで選択を伸ばす。2 回目・3 回目の
            // 押下は語・行を選ぶ (OS の欄と同じ)。押した所にキャレットを置くのは `press_focus`。
            self.field_drag = None;
            if let Some(h) = hit.as_ref().filter(|h| h.focusable)
                && let Some(id) = h.id.as_deref()
                && let Some(field) = self.managed_text_field(id)
            {
                let (fx, fy) = (pt.x - h.rect.origin.x, pt.y - h.rect.origin.y);
                match click_count {
                    2 => field.request_word(fx, fy),
                    n if n >= 3 => field.request_line(fx, fy),
                    _ => {}
                }
                self.field_drag = Some(FieldDrag {
                    id: id.to_string(),
                    origin: h.rect.origin,
                    from: pt,
                    // 語・行を選んだ後は、手のぶれで選択が崩れないようドラッグでは伸ばさない。
                    extend: click_count <= 1,
                    moved: false,
                });
            }
            // クリック (つかんで動かせる要素でも鳴る)。無効な要素は鳴らないが押下は吸う (#62)。
            let click_target = hit.as_ref().and_then(|h| h.click.clone());
            // 押した要素が手前の木 (menu・modal) か。手前の文字は選べないので、
            // その下の本文に当たっても待たない (#111)。
            let target_overlay = hit.as_ref().is_some_and(|h| h.click.is_some() && h.overlay);
            let pending_drag = hit.as_ref().and_then(|h| h.drag.clone().map(|d| (d, h.id.clone())));
            // 押せる要素の中の**選べる文字**を押したなら、クリックは離すまで待つ
            // (#111)。動かさずに離せばクリック、ドラッグすれば文字の選択 —
            // ブラウザのリンクの行と同じ。押した瞬間に鳴らすと、一覧の行の文字を
            // 選ぼうとした途端に詳細へ移ってしまう。ボタンの文字 (選べない)・
            // 余白・つかんで動かせる要素は、今までどおり押した瞬間に鳴る。
            let defer = click_target.is_some()
                && !target_overlay
                && pending_drag.is_none()
                && self.app.text_selection_enabled()
                && self.link_at(self.mouse_x, self.mouse_y).is_none()
                && self.hit_test_text(self.mouse_x, self.mouse_y, true).is_some();
            if defer {
                self.deferred_click =
                    click_target.clone().map(|id| (id, click_count, (self.mouse_x, self.mouse_y)));
            } else {
                self.deferred_click = None;
                self.dispatch_click(click_target.as_deref(), click_count, self.mouse_x, self.mouse_y);
            }
            // Blur if clicked on a non-focusable region (or empty area)
            if !focus_set && !keep_focus {
                self.focused_id = None;
            }
            // Start pending drag if a draggable element was hit
            let had_pending_drag = pending_drag.is_some();
            if let Some((data, source_id)) = pending_drag {
                self.drag_manager.start_pending(data, source_id, self.mouse_x, self.mouse_y);
            }

            // Text selection: テキスト上の mouse_down は常に selection 起点
            // として扱う。 sabitori の `clickable` flag は id 付き要素を全て
            // true にする仕様 (= sabitori-markdown の heading / image / scroll
            // container も clickable 扱い) なので、 clickable を gate に
            // すると本文上ですら selection できない。 on_click は別途
            // 上のループで既に発火済みなので click と selection が両立する。
            // 「ボタンを click」 = drag 無し → mouse_up で anchor==head 解除
            // 「テキストを drag」 = drag → selection 確定。
            if let Some((link_id, _)) = self.link_at(self.mouse_x, self.mouse_y) {
                // 本文中リンク click → その id を on_click 発火し遷移。
                // selection の起点にはしない（drag より優先）。
                self.app.on_click(&link_id);
                self.selection = None;
                self.selecting = false;
            } else if had_pending_drag || self.field_drag.is_some() || !self.app.text_selection_enabled() {
                // 明示的に draggable な要素は drag system 優先で selection 解除。
                // app が selection 自体を切っている場合も同じ扱い (#67)。
                self.selection = None;
                self.selecting = false;
            } else if let Some(hit) = self.hit_test_text(self.mouse_x, self.mouse_y, true) {
                let snap = self
                    .text_layouts
                    .iter()
                    .find(|l| l.text_idx == hit.0)
                    .map(|l| l.content.clone())
                    .unwrap_or_default();
                self.selection = Some(TextSelection {
                    anchor: hit,
                    head: hit,
                    anchor_content: snap.clone(),
                    head_content: snap,
                });
                self.selecting = true;
                self.selection_handles = false;
            } else {
                // 空白領域 click → 既存 selection を取り消す。
                self.selection = None;
                self.selecting = false;
            }
        }
        // Focus / pending-drag transitions feed the capture snapshot.
        self.push_ui_capture();
    
    }

    /// 生の相対マウスモーション (`DeviceEvent::MouseMotion`)。3D シーンのアプリ
    /// (`SceneApp::on_raw_motion`) にだけ渡す。直に描き直さず無効化だけする — 出す /
    /// 出さないを `about_to_wait` の 1 か所に集める (ドラッグ中は 1000Hz 級で来る)。
    pub(crate) fn raw_motion(&mut self, dx: f64, dy: f64) {
        if let Some(scene) = self.scene.as_ref() {
            scene.on_raw_motion(&mut self.app, dx, dy);
            self.dirty = true;
        }
    }

    /// 押下で焦点を動かす (マウスとタッチで共有)。焦点を受ける要素なら焦点を当て、
    /// 登録済みのテキスト欄なら**押した場所にキャレットを置く** — 欄の内側が原点の
    /// 座標に直して渡し、解決は次の `view()` でやる (実フォントで測れるのがそこだけ
    /// なので)。焦点を当てたら `true` (外すかどうかは呼び手が決める)。
    fn press_focus(&mut self, hit: Option<&crate::runtime_shared::PressHit>, pt: sabitori_core::Point) -> bool {
        let Some(hit) = hit.filter(|h| h.focusable) else { return false };
        self.focused_id = hit.id.clone();
        if let Some(id) = hit.id.as_deref()
            && let Some(field) = self.managed_text_field(id)
        {
            field.request_point(pt.x - hit.rect.origin.x, pt.y - hit.rect.origin.y, self.modifiers.shift);
        }
        true
    }

    /// 指 1 本ぶんのタッチの処理本体 (`WindowEvent::Touch` から、座標を論理 px に
    /// 直して呼ぶ)。窓の無いテストから同じ道を通せるように切り出してある。
    pub(crate) fn handle_touch(
        &mut self,
        phase: winit::event::TouchPhase,
        touch_id: u64,
        x: f32,
        y: f32,
    ) {
        let pos = sabitori_core::Point::new(x, y);
        let id = touch_id.saturating_add(1);
        // 連続タップの回数。押下で数え、タップ (解放) の時に
        // `on_double_click` の判定へ使うので `TouchDrag` にも載せる。
        let click_count = if matches!(phase, winit::event::TouchPhase::Started) {
            self.clicks.press_now(pos, None, PointerKind::Touch)
        } else {
            1
        };

        // Always update active_touches tracking and forward raw events.
        match phase {
            winit::event::TouchPhase::Started => {
                self.active_touches.insert(touch_id, (x, y));
                self.app.on_input(&InputEvent::PointerPressed {
                    id,
                    kind: PointerKind::Touch,
                    position: pos,
                    button: None,
                    modifiers: self.modifiers,
                    click_count,
                });
                self.pressed_id = self.hit_id_at(x, y);
            }
            winit::event::TouchPhase::Moved => {
                self.active_touches.insert(touch_id, (x, y));
                self.app.on_input(&InputEvent::PointerMoved {
                    id,
                    kind: PointerKind::Touch,
                    position: pos,
                    modifiers: self.modifiers,
                });
            }
            winit::event::TouchPhase::Ended => {
                self.active_touches.remove(&touch_id);
                self.app.on_input(&InputEvent::PointerReleased {
                    id,
                    kind: PointerKind::Touch,
                    position: pos,
                    button: None,
                    modifiers: self.modifiers,
                });
                self.pressed_id = None;
            }
            winit::event::TouchPhase::Cancelled => {
                self.active_touches.remove(&touch_id);
                self.app.on_input(&InputEvent::PointerCancelled {
                    id,
                    kind: PointerKind::Touch,
                });
                self.pressed_id = None;
            }
        }

        // Mouse owns the primary flow → skip touch-driven logic.
        if self.primary_input == PrimaryInput::Mouse {
            return;
        }
        if self.primary_input == PrimaryInput::None
            && matches!(phase, winit::event::TouchPhase::Started)
        {
            self.primary_input = PrimaryInput::Touch;
        }

        match phase {
            winit::event::TouchPhase::Started => {
                let count = self.active_touches.len();
                if count == 1 {
                    // First finger — set up single-touch drag.
                    self.mouse_x = x;
                    self.mouse_y = y;
                    self.deferred_click = None;

                    // 指で作った選択のつまみを押したなら、その端を動かす (#108)。
                    // 押した先のボタンやスクロールには渡さない。
                    if let Some(select) = self.grab_selection_handle(x, y) {
                        self.touch_drag = Some(TouchDrag {
                            id: touch_id,
                            start: (x, y),
                            last: (x, y),
                            last_move_time: None,
                            click_target: None,
                            scroll_target: None,
                            moved_beyond_slop: true,
                            click_count,
                            held: 0.0,
                            select: Some(select),
                            held_drag: None,
                            long_pressed: false,
                        });
                        return;
                    }

                    // 判定はマウスと同じ 1 本 (`press_hit`)。焦点を当て、テキスト欄なら
                    // 押した所にキャレットを置く。確かめのダイアログの上では焦点を外さない。
                    let keep_focus = self.ask_dialog.is_open();
                    let hit = self.last_build.as_ref().and_then(|b| crate::runtime_shared::press_hit(b, pos));
                    let click_target = hit.as_ref().and_then(|h| h.click.clone());
                    let pending_drag = hit.as_ref().and_then(|h| h.drag.clone().map(|d| (d, h.id.clone())));
                    if self.last_build.is_some() && !self.press_focus(hit.as_ref(), pos) && !keep_focus {
                        self.focused_id = None;
                    }
                    let mut scroll_target: Option<String> = None;
                    if let Some(ref build) = self.last_build {
                        for region in &build.hit_regions {
                            if region.rect.contains(pos)
                                && let Some(ref rid) = region.id
                                    && self.scroll_states.contains_key(rid) {
                                        scroll_target = Some(rid.clone());
                                        break;
                                    }
                        }
                    }

                    // If the touch landed on a managed scroll container,
                    // begin a drag so any in-flight fling stops here.
                    if let Some(ref sid) = scroll_target
                        && let Some(sv) = self.scroll_states.get_mut(sid) {
                            sv.begin_drag();
                        }
                    // スクロールする欄の中では、指はまずスクロール。つかめる要素も
                    // 長押しまでは預かるだけ (`check_long_press` でつかむ)。
                    let held_drag = match pending_drag {
                        Some(drag) if scroll_target.is_some() => Some(drag),
                        Some((data, source_id)) => {
                            self.drag_manager.start_pending(data, source_id, x, y);
                            None
                        }
                        None => None,
                    };
                    self.touch_drag = Some(TouchDrag {
                        id: touch_id,
                        start: (x, y),
                        last: (x, y),
                        last_move_time: None,
                        click_target,
                        scroll_target,
                        moved_beyond_slop: false,
                        click_count,
                        held: 0.0,
                        select: None,
                        held_drag,
                        long_pressed: false,
                    });
                } else if count == 2 && self.pinch.is_none() {
                    // Second finger — promote to pinch. Cancel the
                    // single-touch drag so no tap fires and no scroll
                    // keeps running under the gesture.
                    if let Some(ref mut td) = self.touch_drag {
                        td.moved_beyond_slop = true;
                    }
                    self.drag_manager.cancel();

                    let ids: Vec<u64> = self.active_touches.keys().copied().collect();
                    // Pick the current touch + whichever other finger is active.
                    let id_a = ids[0];
                    let id_b = if ids[1] == id_a { ids[0] } else { ids[1] };
                    let (other_a, other_b) =
                        if id_a == touch_id { (id_b, id_a) } else { (id_a, id_b) };
                    if let Some((dist, center)) =
                        pinch_metrics(&self.active_touches, other_a, other_b)
                    {
                        self.pinch = Some(PinchGesture {
                            id_a: other_a,
                            id_b: other_b,
                            start_distance: dist.max(1.0),
                        });
                        self.app.on_pinch_start(center.0, center.1);
                    }
                }
                // count >= 3: ignore, pinch already active (or would be with 2).
            }
            winit::event::TouchPhase::Moved => {
                // Pinch takes precedence over single-touch drag.
                if let Some(ref pinch) = self.pinch {
                    if (touch_id == pinch.id_a || touch_id == pinch.id_b)
                        && let Some((dist, center)) =
                            pinch_metrics(&self.active_touches, pinch.id_a, pinch.id_b)
                        {
                            let scale = dist / pinch.start_distance;
                            self.app.on_pinch(scale, center.0, center.1);
                        }
                } else if self
                    .touch_drag
                    .as_ref()
                    .map(|t| t.id == touch_id)
                    .unwrap_or(false)
                {
                    // 指で選んでいる最中は、範囲を動かすだけ (スクロールしない)。
                    if let Some(select) = self.touch_drag.as_ref().and_then(|t| t.select) {
                        self.move_touch_selection(select, x, y);
                        return;
                    }
                    self.mouse_x = x;
                    self.mouse_y = y;
                    self.update_hover();
                    self.app.on_pointer_move(x, y);

                    if let Some(ref mut td) = self.touch_drag {
                        let dx = x - td.last.0;
                        let dy = y - td.last.1;
                        td.last = (x, y);
                        let now = Instant::now();
                        let dt = td
                            .last_move_time
                            .map(|t| (now - t).as_secs_f32())
                            .unwrap_or(0.0);
                        td.last_move_time = Some(now);
                        let total_dx = x - td.start.0;
                        let total_dy = y - td.start.1;
                        if !td.moved_beyond_slop
                            && (total_dx * total_dx + total_dy * total_dy).sqrt()
                                > TOUCH_SLOP
                        {
                            td.moved_beyond_slop = true;
                        }
                        self.drag_manager.on_move(x, y);
                        if !self.drag_manager.is_active() && td.moved_beyond_slop
                            && let Some(ref sid) = td.scroll_target
                                && let Some(sv) = self.scroll_states.get_mut(sid) {
                                    sv.drag_by(dx, dy, dt);
                                }
                    }
                }
            }
            winit::event::TouchPhase::Ended | winit::event::TouchPhase::Cancelled => {
                let is_cancel = matches!(phase, winit::event::TouchPhase::Cancelled);
                if !is_cancel {
                    self.keyboard_gate.note_input(Instant::now());
                }

                // End pinch if one of its fingers lifted.
                if let Some(pinch) = self.pinch.as_ref() {
                    if touch_id == pinch.id_a || touch_id == pinch.id_b {
                        self.pinch = None;
                        self.app.on_pinch_end();
                        // Don't resume single-drag; require full lift.
                        // Any in-flight fling on the original target is killed.
                        if let Some(td) = self.touch_drag.take()
                            && let Some(sid) = td.scroll_target
                                && let Some(sv) = self.scroll_states.get_mut(&sid) {
                                    sv.cancel_fling();
                                }
                        self.drag_manager.cancel();
                    }
                } else if self
                    .touch_drag
                    .as_ref()
                    .map(|t| t.id == touch_id)
                    .unwrap_or(false)
                {
                    let td = self.touch_drag.take();
                    // 長押しして、動かさずに離した: 何にするかはアプリ (`on_long_press`)。
                    // 受けたらクリックにしない。長押しでつかんでいた物は落とさずに放す
                    // (浮かせたのは合図だけ)。受けなければ今までどおり。
                    let long_press_taken = !is_cancel
                        && td.as_ref().is_some_and(|t| t.long_pressed && !t.moved_beyond_slop)
                        && self.touch_long_press(x, y);
                    if long_press_taken {
                        self.drag_manager.cancel();
                    }
                    let drop_completed = self.drag_manager.on_release();
                    if let Some((data, _source_id)) = drop_completed {
                        if !is_cancel
                            && let Some(ref build) = self.last_build
                                && let Some(target_id) = build
                                    .hit_regions
                                    .iter()
                                    .find(|r| r.drop_zone && r.rect.contains(pos))
                                    .and_then(|r| r.id.as_ref())
                                {
                                    self.app.on_drop(&data, target_id);
                                }
                        // Drag-and-drop path: no scroll fling, just reset state.
                        if let Some(td) = td
                            && let Some(sid) = td.scroll_target
                                && let Some(sv) = self.scroll_states.get_mut(&sid) {
                                    sv.cancel_fling();
                                }
                    } else if let Some(td) = td {
                        // Hand off to fling on release, or kill on cancel.
                        if let Some(ref sid) = td.scroll_target
                            && let Some(sv) = self.scroll_states.get_mut(sid) {
                                if is_cancel {
                                    sv.cancel_fling();
                                } else {
                                    // 最後の動きから離すまで。止めてから離したなら、滑らせない。
                                    let still = td.last_move_time.map_or(0.0, |t| t.elapsed().as_secs_f32());
                                    sv.end_drag_after(still);
                                }
                            }
                        if !long_press_taken && !is_cancel && !td.moved_beyond_slop && td.select.is_none() {
                            self.dispatch_click(
                                td.click_target.as_deref(),
                                td.click_count,
                                x,
                                y,
                            );
                            // 本文中のリンクをタップしたら、その id で `on_click` を鳴らす
                            // (マウスで押したときと同じ。前はタップでは鳴らなかった)。
                            let (sx, sy) = td.start;
                            if let Some((link_id, _)) = self.link_at(sx, sy) {
                                self.app.on_click(&link_id);
                            }
                            // 選択の外をタップしたら解除 (#108)。押した先の
                            // `on_click` が先 — 「マーカー」ボタンが範囲を読める。
                            if self.selection.is_some() {
                                self.selection = None;
                                self.selection_handles = false;
                                self.dirty = true;
                            }
                            // Android: 焦点を受ける所をタップしたらキーボードを出す。
                            // `set_ime_allowed(true)` の表示要求は「暗黙」で、利用者の
                            // 操作に結び付かない (起動時の 1 回など) と黙って無視される。
                            // 焦点が最初から決まっているアプリ (端末) では、それきり
                            // 出す機会が無かった。タップへの応答なら明示の要求で通る
                            #[cfg(target_os = "android")]
                            if self.app.ime_allowed()
                                && self.app.tap_raises_keyboard(td.click_count)
                                && let Some(app) = sabitori_window::android::app()
                                && self.last_build.as_ref().is_some_and(|b| {
                                    crate::runtime_shared::tap_wants_keyboard(b, sabitori_core::Point::new(sx, sy))
                                })
                            {
                                app.show_soft_input(false);
                            }
                            #[cfg(target_os = "ios")]
                            {
                                let wants = self.last_build.as_ref().is_some_and(|b| {
                                    crate::runtime_shared::tap_wants_keyboard(b, sabitori_core::Point::new(sx, sy))
                                });
                                if self.keyboard_gate.on_tap(wants, self.app.ime_allowed())
                                    == crate::keyboard_gate::KeyboardAction::Show
                                {
                                    crate::ios_keyboard::set_active_for(true, || "tap".to_string());
                                }
                            }
                        }
                    }
                    if is_cancel {
                        self.drag_manager.cancel();
                    }
                    self.app.on_pointer_up();
                }

                // Release primary-input ownership when the last finger lifts.
                if self.active_touches.is_empty()
                    && self.primary_input == PrimaryInput::Touch
                {
                    self.primary_input = PrimaryInput::None;
                    // 指には「上にある」が無い。離したら解く。残すと、ホバーで出る物
                    // (タブの ✕ など) が、見えないまま次のタップの下で押せる。
                    if self.hovered_id.take().is_some() {
                        self.app.on_hover_change(None);
                        self.dirty = true;
                    }
                }
            }
        }
    }

    /// 押した所が、指で作った選択のつまみか (#108)。つまみなら、その端を動かす
    /// 状態を返す。
    fn grab_selection_handle(&self, x: f32, y: f32) -> Option<crate::touch_select::TouchSelect> {
        use crate::touch_select::{ends, grabbed, TouchSelect};
        if !self.selection_handles {
            return None;
        }
        // 押した所にアプリのボタン (選択の近くに出した「マーカー」のメニューなど)
        // があれば、そちらが先。つまみの届く範囲は指の太さぶん広いので、すぐ下に
        // 置いたメニューと重なる。
        if self.control_at(x, y) {
            return None;
        }
        let sel = self.selection.as_ref().filter(|s| !s.is_empty())?;
        let (start, end) = sel.range_normalized();
        let e = ends(start, end, &self.text_layouts);
        let which = grabbed(e, x, y)?;
        let (fixed, (_, top, h)) = if which == 0 { (end, e[0]?) } else { (start, e[1]?) };
        Some(TouchSelect::Handle { fixed, dy: top + h * 0.5 - y })
    }

    /// その点のいちばん手前の触れる要素が、押されると何かするもの (クリックの
    /// 処理を持つ・ボタン・つかんで動かせる) か。
    ///
    /// ボタンを役割でも見るのは、id を `on_click` で受ける書き方では、処理を持つかどうかが
    /// ランタイムから分からないため。
    fn control_at(&self, x: f32, y: f32) -> bool {
        let pt = sabitori_core::Point::new(x, y);
        self.last_build.as_ref().is_some_and(|b| {
            b.hit_regions
                .iter()
                .find(|r| r.is_interactive() && r.rect.contains(pt))
                .is_some_and(|r| {
                    let button = r.role == Some(sabitori_core::element::Role::Button) && !r.disabled;
                    r.has_click_handler || button || r.drag_data.is_some()
                })
        })
    }

    /// 指で選んでいる最中に指が動いた (#108)。
    fn move_touch_selection(&mut self, select: crate::touch_select::TouchSelect, x: f32, y: f32) {
        use crate::touch_select::TouchSelect;
        let dy = match select {
            TouchSelect::Handle { dy, .. } => dy,
            TouchSelect::Word { .. } => 0.0,
        };
        let Some(hit) = self.hit_test_text(x, y + dy, false) else { return };
        let (anchor, head) = match select {
            // 長押しでつかんだ語は、どちらへ伸ばしても含んだまま。
            TouchSelect::Word { idx, start, end } => {
                if hit < (idx, start) {
                    ((idx, end), hit)
                } else if hit > (idx, end) {
                    ((idx, start), hit)
                } else {
                    ((idx, start), (idx, end))
                }
            }
            TouchSelect::Handle { fixed, .. } => (fixed, hit),
        };
        // 両端が重なる所まで縮めない (空になると選択ごと消える)。
        if anchor == head {
            return;
        }
        let content = |idx: usize| {
            self.text_layouts
                .iter()
                .find(|l| l.text_idx == idx)
                .map(|l| l.content.clone())
                .unwrap_or_default()
        };
        let (anchor_content, head_content) = (content(anchor.0), content(head.0));
        if let Some(sel) = self.selection.as_mut() {
            sel.anchor = anchor;
            sel.head = head;
            sel.anchor_content = anchor_content;
            sel.head_content = head_content;
            self.dirty = true;
        }
    }

    /// 長押しを数える。指を [`crate::touch_select::LONG_PRESS_SECS`] 秒止めたら、
    /// その下の語を選ぶ (#108)。語を選ばない所では、離したときに右クリックにする
    /// ([`TouchDrag::long_pressed`])。
    fn check_long_press(&mut self, dt: f32) {
        use crate::touch_select::LONG_PRESS_SECS;
        if self.pinch.is_some() || self.drag_manager.is_active() {
            return;
        }
        let Some(td) = self.touch_drag.as_mut() else { return };
        if td.select.is_some() || td.moved_beyond_slop {
            return;
        }
        let before = td.held;
        td.held += dt;
        // 閾値をまたいだ 1 回だけ。
        if !(before < LONG_PRESS_SECS && td.held >= LONG_PRESS_SECS) {
            return;
        }
        // 預かっていたドラッグを、ここでつかむ (浮かせて、長押しが効いたと見せる)。
        // 動かせばそのままドラッグ。動かさずに離したら `on_long_press` を聞く (解放の
        // 側)。つかんでいる間はスクロールしない (`TouchPhase::Moved`)。
        if let Some((data, source_id)) = td.held_drag.take() {
            td.long_pressed = true;
            if let Some(sv) = td.scroll_target.clone().and_then(|sid| self.scroll_states.get_mut(&sid)) {
                sv.cancel_fling();
            }
            self.drag_manager.start_active(data, source_id);
            self.dirty = true;
            return;
        }
        if !self.select_word_by_long_press()
            && let Some(td) = self.touch_drag.as_mut()
        {
            td.long_pressed = true;
        }
    }

    /// 長押しした指の下の語を選ぶ (#108)。選んだら `true`。
    fn select_word_by_long_press(&mut self) -> bool {
        use crate::touch_select::{word_range, TouchSelect};
        if !self.app.text_selection_enabled() {
            return false;
        }
        let Some((sx, sy)) = self.touch_drag.as_ref().map(|td| td.start) else {
            return false;
        };
        // つかんで動かせる要素 (かんばんのカード・並べ替えの行) は、押したまま
        // 動かすのがドラッグ。本文中のリンクは押すと移る。どちらも文字を選ばない
        // (マウスの側と同じ優先順)。
        let draggable = self.last_build.as_ref().is_some_and(|b| {
            let pt = sabitori_core::Point::new(sx, sy);
            b.hit_regions
                .iter()
                .find(|r| r.is_interactive() && r.rect.contains(pt))
                .is_some_and(|r| r.drag_data.is_some())
        });
        if draggable || self.link_at(sx, sy).is_some() {
            return false;
        }
        let Some((idx, byte)) = Self::hit_test_text_in(&self.text_layouts, sx, sy, true) else {
            return false;
        };
        let Some(layout) = self.text_layouts.iter().find(|l| l.text_idx == idx) else { return false };
        let content = layout.content.clone();
        // 当たり判定が返すのはキャレット (字の間) の位置で、字の右半分を押すと次の
        // 字の頭になる。語は**指の下の字**から決める。
        let byte = layout
            .hits
            .iter()
            .find(|h| sx >= h.x && sx < h.x + h.w && sy >= h.y && sy < h.y + h.h)
            .map_or(byte, |h| h.byte_start);
        let (start, end) = word_range(&content, byte);
        if start == end {
            return false;
        }
        // 選んだら、この指はもうスクロールもタップもしない。
        let td = self.touch_drag.as_mut().expect("上で見た");
        td.select = Some(TouchSelect::Word { idx, start, end });
        if let Some(sv) = td.scroll_target.clone().and_then(|sid| self.scroll_states.get_mut(&sid)) {
            sv.cancel_fling();
        }
        self.drag_manager.cancel();
        self.selection = Some(TextSelection {
            anchor: (idx, start),
            head: (idx, end),
            anchor_content: content.clone(),
            head_content: content,
        });
        self.selecting = false;
        self.selection_handles = true;
        self.dirty = true;
        true
    }

    /// 指で作った選択の両端のつまみ (#108)。選択の色を不透明にして描く。
    ///
    /// 描画中は renderer を可変で借りているので、`self` ではなく欄を受け取る。
    fn selection_handle_rects(
        handles: bool,
        selection: Option<&TextSelection>,
        text_layouts: &[crate::bridge::TextHitLayout],
        sel_bg: sabitori_core::Color,
    ) -> Vec<sabitori_gpu::RectInstance> {
        if !handles {
            return Vec::new();
        }
        let Some(sel) = selection.filter(|s| !s.is_empty()) else { return Vec::new() };
        let (start, end) = sel.range_normalized();
        let e = crate::touch_select::ends(start, end, text_layouts);
        crate::touch_select::handle_rects(e, sabitori_core::Color { a: 1.0, ..sel_bg })
    }

    /// 長押しを待っている (指が止まったまま、まだ選んでいない)。iOS は何も
    /// 描かない間ループを寝かせるので、これが立っている間は起こし続ける —
    /// 動かない指からはイベントが来ず、時間を数えられない。
    #[cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]
    fn long_press_pending(&self) -> bool {
        self.touch_drag.as_ref().is_some_and(|t| {
            t.select.is_none() && !t.moved_beyond_slop && t.held < crate::touch_select::LONG_PRESS_SECS
        })
    }

    /// 窓が手前に来た / 手前でなくなった。
    ///
    /// 手前でなくなったら、つかみかけ・つかんでいる物を放す。押している間に別のアプリが
    /// 前に出ると (ダブルクリックでファイルを開いたときなど)、離しはこの窓に戻って
    /// こない。放さずにおくと、ボタンを押していないのに 5px 動かしただけでつかんだことに
    /// なり、窓の外へ出た瞬間に [`DeclarativeApp::on_drag_out`] が走る。
    pub(crate) fn window_focus_changed(&mut self, focused: bool) {
        if !focused {
            self.drag_manager.cancel();
        }
        self.app.on_window_focus(focused);
    }

    /// カーソルが窓の外へ出た。つかんでいれば、ボタンを押しているときだけ
    /// [`DeclarativeApp::on_drag_out`] でアプリへ渡す (OS のドラッグへ引き継げる)。
    ///
    /// `button_held` は OS に聞いた今のボタン (macOS は
    /// [`primary_button_held`](crate::macos_drag::primary_button_held))。離しを
    /// 取りこぼして残ったつかみを渡すと、アプリが始めた OS のドラッグがその場で
    /// 落ち、ファイラならファイルがカーソルの下 (デスクトップなど) へ移ってしまう。
    /// 押していないなら、つかみかけ (まだ 5px 動いていない) も残さない。
    pub(crate) fn drag_left_window(&mut self, button_held: bool) {
        if !button_held {
            self.drag_manager.cancel();
            return;
        }
        if let Some((data, _source_id)) = self.drag_manager.drag_info() {
            // 掴んだ絵を OS のドラッグへ引き継ぐ (アプリがここで OS のドラッグを
            // 始めれば、その絵になる)
            #[cfg(target_os = "macos")]
            crate::macos_drag::set_drag_out_image(self.snapshot_ghost());
            self.app.on_drag_out(&data);
            #[cfg(target_os = "macos")]
            crate::macos_drag::set_drag_out_image(None);
            self.drag_manager.cancel();
        }
    }

    /// 主ボタン解放の処理本体。 [`Self::press_primary`] と同じ理由で切り出してある。
    pub(crate) fn release_primary(&mut self) {
        self.keyboard_gate.note_input(Instant::now());
        // 掴んでいたなら、その離しは帯の物。**押しを食った以上、離しも食う**
        // （渡すと、掴んだ所の下に居る物が「押して離した」を受け取る）。
        if self.bars.release() {
            self.dirty = true;
            return;
        }
        self.app.on_input(&InputEvent::PointerReleased {
            id: MOUSE_POINTER_ID,
            kind: PointerKind::Mouse,
            position: sabitori_core::Point::new(self.mouse_x, self.mouse_y),
            button: Some(InputMouseButton::Left),
            modifiers: self.modifiers,
        });
        self.pressed_id = None;
        self.field_drag = None;
        // text selection drag 終了。 selection 自体は維持して Cmd+C を待つ。
        self.selecting = false;
        // 押した所で待っていたクリック (#111): 文字を選ばずに離したなら鳴らす。
        // ドラッグして選んだなら、それは選択であってクリックではない。
        //
        // 手のぶれ (数 px) はクリック。字の真ん中をまたぐだけで 1 字選ばれるので、
        // 選択ができたかではなく、**どれだけ動いたか**で分ける。
        if let Some((id, count, (px, py))) = self.deferred_click.take() {
            let moved = ((self.mouse_x - px).powi(2) + (self.mouse_y - py).powi(2)).sqrt();
            if moved <= CLICK_SLOP {
                // ぶれで選ばれた 1〜2 字は、クリックの意図なので消す。
                self.selection = None;
                self.dispatch_click(Some(&id), count, self.mouse_x, self.mouse_y);
            }
        }
        // 1 文字も範囲が無いなら (= 単なる click) 視覚 noise になるので消す。
        if let Some(ref sel) = self.selection
            && sel.is_empty() {
                self.selection = None;
            }
        // Complete drag if active
        if let Some((data, _source_id)) = self.drag_manager.on_release() {
            // Find drop zone under cursor
            if let Some(ref build) = self.last_build {
                let pt = sabitori_core::Point::new(self.mouse_x, self.mouse_y);
                if let Some(target_id) = build.hit_regions.iter()
                    .find(|r| r.drop_zone && r.rect.contains(pt))
                    .and_then(|r| r.id.as_ref())
                {
                    self.app.on_drop(&data, target_id);
                }
            }
        }
        self.app.on_pointer_up();
        // Drag end may flip `wants_pointer` back off.
        self.push_ui_capture();
    
    }

    /// ⌘/Ctrl + C・X の実務。 `cut` が立っていれば切り取り、 でなければコピー。
    ///
    /// **能力を持つ層はここだけ。** 欄 (`sabitori-widgets`) の依存は
    /// core / style / anim / input で、 `arboard` はこの crate にしか無い。
    /// 欄はキーを消費せずに降ろしてくる (`TextInputInner::on_key`) ので、
    /// 受け取ってここで完結させる (issue #33)。
    ///
    /// | フォーカス | コピー元 | 切り取り |
    /// |---|---|---|
    /// | 登録済みの欄 | その欄の選択範囲 | できる |
    /// | それ以外 | 画面の視覚選択 (`selected_text`) | **しない** |
    ///
    /// 視覚選択 (画面のテキストをドラッグでなぞったもの) は**読み取り専用**なので、
    /// 切り取りは成立しない。 クリップボードにだけ入れて元が残る形にはしない —
    /// それはコピーを切り取りと名乗らせるのと同じで、 「切り取ったのに残っている」
    /// という嘘になる。 何も起きない方が正直。
    ///
    /// 切り取りは **書けてから消す**。 順序が逆だと、 クリップボードに書けなかった
    /// とき (wasm、 arboard がハンドルを開けない環境) に切り取った文字列がどこにも
    /// 残らない — issue #33 で報告された症状そのものを、 別の原因で再現してしまう。
    fn copy_or_cut(&mut self, cut: bool) {
        let Some((text, cuttable)) = self.clipboard_selection() else { return };
        if cut && !cuttable {
            return;
        }
        if crate::clipboard::write_text(&text) && cut {
            self.cut_focused_selection();
        }
    }

    /// クリップボードへ出す文字列と、**それを切り取れるか**。
    ///
    /// 上の表のとおり: フォーカス中の登録済みの欄が優先で、そこからなら切り取れる。
    /// 欄に居なければ画面の視覚選択で、こちらは読み取り専用。伏字の欄 (#61) は
    /// どちらにもしない — 画面が ● でもクリップボードへ出るのは平文なので。
    ///
    /// native の ⌘C / ⌘X と、web の `copy` / `cut` イベント (#76) が**同じ規則**を
    /// 見るように 1 箇所にしてある。片方だけ直すと、web でだけ伏字が漏れる、
    /// といった形で割れる。
    pub(crate) fn clipboard_selection(&self) -> Option<(String, bool)> {
        let field = self
            .focused_id
            .as_deref()
            .and_then(|id| self.managed_text_field(id));
        match field {
            Some(field) => {
                if field.is_secure() {
                    return None;
                }
                field
                    .selected_text()
                    .filter(|t| !t.is_empty())
                    .map(|t| (t, true))
            }
            None => self.selected_text().map(|t| (t, false)),
        }
    }

    /// フォーカス中の欄の選択範囲を消す。**書けてから呼ぶこと** (issue #33)。
    pub(crate) fn cut_focused_selection(&mut self) {
        let field = self
            .focused_id
            .clone()
            .and_then(|id| self.managed_text_field(&id).cloned());
        if let Some(field) = field
            && !field.is_secure() {
                field.cut_selection();
            }
    }

    /// 文字の入力 (IME の変換・確定、iOS / web の文字) を、登録済みの欄 → 焦点の
    /// 要素 → アプリの順に配る。窓の中に確かめのダイアログを出している間は
    /// 誰にも渡さない (下の欄に文字が入らないように)。
    fn dispatch_text_event(&mut self, event: &InputEvent) {
        if self.ask_dialog.is_open() {
            return;
        }
        let handled = self.route_to_managed(event)
            || match self.focused_id.clone() {
                Some(id) => self.app.on_focused_input(&id, event),
                None => false,
            };
        if !handled {
            self.app.on_input(event);
        }
    }

    pub(crate) fn handle_key_input(&mut self, key: Key, pressed: bool, chars: Vec<char>) {
        if pressed {
            self.keyboard_gate.note_input(Instant::now());
        }
        // 窓の中に確かめのダイアログを出している間は、キーは全部そちらへ
        // (Return / Esc でボタンを押す)。下の画面の欄やアプリには渡さない。
        if self.ask_dialog.is_open() {
            if pressed {
                self.ask_dialog.on_key(key);
                self.dirty = true;
            }
            return;
        }
        // 配る順が要点: **アプリが先、既定動作があと**。
        //
        // 以前は既定動作 (コピー・選択解除・フォーカス移動) を先に実行してから
        // イベントを配っていて、 `on_input` の戻り値もどこでも読んでいなかった。
        // doc は "Return true if handled" と言っているのに、 `true` を返しても
        // 既定動作はそのまま走る — 契約が嘘になっていた (issue #18)。
        // アプリが独自キーバインドを持てるよう、 消費されたら既定動作を止める。
        let key_event = InputEvent::KeyInput {
            key,
            pressed,
            modifiers: self.modifiers,
        };

        // フォーカス中の要素 → アプリ の順。 Tab / Escape は「フォーカス操作
        // そのもの」なので、 フィールドには渡さない (テキスト欄が Tab を食べて
        // しまうと移動できなくなる)。
        let handled_by_focus = if key != Key::Tab && key != Key::Escape {
            // 登録済みの欄が先。 id の借用と `&mut self` が重なるので clone で外す。
            self.route_to_managed(&key_event)
                || match self.focused_id.clone() {
                    Some(id) => self.app.on_focused_input(&id, &key_event),
                    None => false,
                }
        } else { false };
        // 押下・解放の**両方**を配る。押下だけを配っていた頃は、⇧の押下は届くのに
        // 解放が来ないので、アプリ側で「押しっぱなし」を保持すると二度と落ちなかった。
        let handled = handled_by_focus || self.app.on_input(&key_event);

        // 既定動作は押下のみ、 かつ誰も消費しなかったときだけ。 解放でも走らせると
        // ⇧を離しただけで選択が消える、といった挙動になる。
        if pressed && !handled {
            // ── クリップボード (⌘/Ctrl + C / X / V) ─────────────────────
            //
            // **3 つともここに置く。** クリップボード (`arboard`) を触れる層は
            // ランタイムだけなので、 欄 (`sabitori-widgets`) は主張せずに降って
            // くるのを待つ。 欄が `true` を返して「上でやってくれ」を表そうとすると、
            // その `true` が #18 の仕組みでここを止めてしまい、 **通知先が消える**
            // (issue #33 — ⌘C が無反応、 ⌘X は消えるだけだった)。
            //
            // 対象の決め方は 3 つで揃えてある:
            //
            // | フォーカス | 対象 |
            // |---|---|
            // | 登録済みの欄 | その欄の選択範囲 |
            // | それ以外 | 画面の視覚選択 / アプリ |
            let is_copy = crate::clipboard::is_copy_shortcut(key, self.modifiers);
            let is_cut = crate::clipboard::is_cut_shortcut(key, self.modifiers);
            if is_copy || is_cut {
                // 0.4.0 より前のコピーは macOS 専用 (pbcopy サブプロセス) で、
                // 他は `let _ = text;` と捨てていた (issue #20)。
                self.copy_or_cut(is_cut);
            }
            // Cmd+V (macOS) / Ctrl+V (other): クリップボードを読んで 1 イベントで配る。
            //
            // 0.4.0 より前は**ペーストの実装がどこにも無かった**。 widgets 側に
            // 受け口のコメントだけがあり、 実際には何も届かなかった (issue #20)。
            // `CharInput` の連打にしないのは、 消費側が undo の単位や IME の状態と
            // 噛み合わせられなくなるため。
            if crate::clipboard::is_paste_shortcut(key, self.modifiers)
                && let Some(text) = crate::clipboard::read_text() {
                    let ev = InputEvent::Paste { text };
                    // 登録済みの欄が先。 他のイベントと同じ順序。
                    if !self.route_to_managed(&ev) {
                        crate::runtime_shared::dispatch(
                            &mut self.app,
                            self.focused_id.as_deref(),
                            &ev,
                        );
                    }
                }
            // Any key other than the copy shortcut dismisses the
            // selection — typing, pasting (Cmd+V), Enter, navigation all
            // end it, like a terminal/editor. Without this the highlight
            // persists after a paste and re-paints over the new text (it
            // looks like you're stuck in "selection mode"). Bare modifier
            // presses map to `Key::Other`, which must NOT clear: holding
            // Cmd to then press C would otherwise wipe the selection
            // before the copy above can read it.
            if !is_copy && key != Key::Other {
                self.selection = None;
            }
            // Escape clears focus
            if key == Key::Escape {
                self.focused_id = None;
            }
            // Tab / Shift+Tab moves focus between focusable elements
            if key == Key::Tab
                && let Some(ref build) = self.last_build {
                    let focusable_ids: Vec<String> = build.hit_regions.iter()
                        .rev() // hit_regions are front-to-back; reverse for document order
                        .filter(|r| r.focusable && r.id.is_some())
                        .map(|r| r.id.clone().unwrap())
                        .collect();
                    if !focusable_ids.is_empty() {
                        let current_idx = self.focused_id.as_ref()
                            .and_then(|id| focusable_ids.iter().position(|f| f == id));
                        let next = if self.modifiers.shift {
                            // Shift+Tab: go backwards
                            match current_idx {
                                Some(0) | None => focusable_ids.len() - 1,
                                Some(i) => i - 1,
                            }
                        } else {
                            // Tab: go forwards
                            match current_idx {
                                Some(i) if i + 1 < focusable_ids.len() => i + 1,
                                _ => 0,
                            }
                        };
                        self.focused_id = Some(focusable_ids[next].clone());
                    }
                }
            // Escape / Tab がフォーカスを動かしたら capture を撮り直す。
            // 配信より後になったので、 アプリはこの frame の `on_input` では
            // 移動前の状態を見る。 移動後は直後の `on_ui_capture` で届く。
            if key == Key::Escape || key == Key::Tab {
                self.push_ui_capture();
            }
        }
        if pressed {
            // テキスト入力として送るべき文字の判定（制御文字の除去、Cmd 押下時の
            // 抑制、Alt を通すか等）は keymap::char_inputs に集約している。
            // ここはルーティングだけ。
            for ch in chars {
                let char_event = InputEvent::CharInput(ch);
                // 登録済みの欄が先。 アプリが二重に処理する余地を作らない。
                let handled = self.route_to_managed(&char_event)
                    || match self.focused_id {
                        Some(ref id) => self.app.on_focused_input(id, &char_event),
                        None => false,
                    };
                if !handled {
                    let handled_by_app = self.app.on_input(&char_event);
                    if !handled_by_app {
                        self.warn_if_typing_went_nowhere();
                    }
                }
            }
        }
    }
    /// `self.text_layouts` を走査して mouse 座標に最も近い (text_idx, byte_offset)
    /// を返す。 hit_regions の hit 判定で取れなかった「テキスト本文上のクリック」
    /// で selection を始めるのに使う。 戻り値 None = どの text 要素にも近くない
    /// (= 領域外)。
    ///
    /// `strict` は「近い」の許容量を決める。
    ///
    /// - `true` (mouse_down): 文字か、その行ボックス＋わずかな許容に**実際に当たった
    ///   時だけ** Some。 これが無いと、 文字の無いキャンバスを押しただけで画面の
    ///   どこかにある label に anchor が立ち、 そのままドラッグすると anchor〜head
    ///   の間の text が全部選択されて画面が青く染まる (#68)。 選択の**開始**は
    ///   厳密でなければならない。
    /// - `false` (drag 中の head 更新): 従来どおり最近傍に snap する。 anchor が既に
    ///   実テキスト上に立っている以上、 そこから外へ払っても選択が伸び続けるのが
    ///   ブラウザを含む一般的な挙動で、 段落の下や左右の余白を通るドラッグで選択が
    ///   途切れないためにも要る。
    fn hit_test_text(&self, x: f32, y: f32, strict: bool) -> Option<(usize, usize)> {
        Self::hit_test_text_in(&self.text_layouts, x, y, strict)
    }

    /// `hit_test_text` の本体。 `self` を取らないので単体テストから叩ける。
    fn hit_test_text_in(
        text_layouts: &[crate::bridge::TextHitLayout],
        x: f32,
        y: f32,
        strict: bool,
    ) -> Option<(usize, usize)> {
        // 行ボックスからの許容距離 (行高に対する倍率)。 縦は行間の中点まで、
        // 横は 1 行高ぶん (≒ 1em 強) — 行末の余白 click を caret 行末に snap
        // させるのに要る幅で、 それ以上離れたら「当たっていない」。
        const SLACK_V: f32 = 0.5;
        const SLACK_H: f32 = 1.0;

        let mut best: Option<(f32, usize, usize)> = None;
        for layout in text_layouts {
            // `.no_select()` / button label は selection の対象外 (#67)。
            if layout.hits.is_empty() || layout.no_select {
                continue;
            }
            // clip_rect 外は無視。 scroll 領域外の text に selection が漏れない。
            if let Some(c) = layout.clip_rect
                && (x < c.origin.x
                    || x > c.origin.x + c.size.width
                    || y < c.origin.y
                    || y > c.origin.y + c.size.height)
                {
                    continue;
                }

            // pass 1: 最も y が近い行 index を選ぶ。
            let mut min_line_dy: f32 = f32::MAX;
            let mut chosen_line: Option<u32> = None;
            for hit in &layout.hits {
                let top = hit.y;
                let bot = hit.y + hit.h;
                let dy = if y < top { top - y } else if y > bot { y - bot } else { 0.0 };
                if dy < min_line_dy {
                    min_line_dy = dy;
                    chosen_line = Some(hit.line_index);
                }
            }
            let Some(line) = chosen_line else { continue };

            // pass 2: その行で x が最も近い glyph を選ぶ。 left half hit → byte_start、
            // right half hit → byte_end (= 次文字の手前)。 行末の余白に落ちたら
            // 最後の glyph の byte_end (= 行末) に snap。
            // 併せて行の実寸 (高さ・左右端) を集める — strict の足切りに使う。
            let mut best_in_line: Option<(f32, &sabitori_text::GlyphHit, bool)> = None;
            let mut line_h: f32 = 0.0;
            let mut line_x0: f32 = f32::MAX;
            let mut line_x1: f32 = f32::MIN;
            for hit in layout.hits.iter().filter(|h| h.line_index == line) {
                line_h = line_h.max(hit.h);
                line_x0 = line_x0.min(hit.x);
                line_x1 = line_x1.max(hit.x + hit.w);
                let mid = hit.x + hit.w * 0.5;
                let dx = (mid - x).abs();
                let is_left = x < mid;
                if best_in_line.is_none_or(|(d, _, _)| dx < d) {
                    best_in_line = Some((dx, hit, is_left));
                }
            }
            let Some((dx, hit, is_left)) = best_in_line else { continue };

            // #68: 距離の足切り。 これが無いと全 text がグローバル最小スコアの
            // 競争に残り続け、 画面のどこを押しても必ずどれかの文字を掴む。
            if strict {
                let h = line_h.max(1.0);
                if min_line_dy > h * SLACK_V {
                    continue;
                }
                let slack = h * SLACK_H;
                if x < line_x0 - slack || x > line_x1 + slack {
                    continue;
                }
            }

            let byte = if is_left { hit.byte_start } else { hit.byte_end };
            let score = min_line_dy + dx;
            if best.is_none_or(|(s, _, _)| score < s) {
                best = Some((score, layout.text_idx, byte));
            }
        }
        best.map(|(_, idx, byte)| (idx, byte))
    }

    /// Selection 範囲を plain text として返す。 (text_idx, byte) の lexicographic
    /// 順に anchor〜head を解釈、 跨いだ text 間は改行で join。
    fn selected_text(&self) -> Option<String> {
        Self::selection_snapshot_of(self.selection.as_ref(), &self.text_layouts).map(|s| s.text)
    }

    /// 選択範囲を、アプリが読める形 ([`sabitori_core::SelectedText`]) にする (#107)。
    /// ⌘C の文字列もここで作る — アプリに渡す範囲と写る文字列が食い違わないように。
    fn selection_snapshot_of(
        selection: Option<&TextSelection>,
        text_layouts: &[crate::bridge::TextHitLayout],
    ) -> Option<sabitori_core::SelectedText> {
        let sel = selection?;
        if sel.is_empty() {
            return None;
        }
        let (start, end) = sel.range_normalized();
        // Join selected pieces by *visual geometry*, not by element index. A
        // text element is one TextDraw, and a layout may emit one element per
        // glyph (e.g. a terminal grid draws an absolutely-positioned element
        // per cell). Blindly joining elements with "\n" would then stack every
        // character on its own line ("縦書き"). Instead:
        //   - newline only when the next piece sits on a lower visual row
        //     (its glyph `y` increased);
        //   - within a row, fill the horizontal gap between pieces with spaces
        //     inferred from glyph x-positions — blank cells are often not
        //     emitted as elements at all, so the space must be reconstructed.
        let mut out = String::new();
        // (row y, x of right edge of last piece, advance estimate) of the
        // previously appended piece — for line/space inference.
        let mut prev: Option<(f32, f32, f32)> = None;
        let mut pieces: Vec<sabitori_core::SelectedPiece> = Vec::new();
        for layout in text_layouts {
            let idx = layout.text_idx;
            // 塗らないものは copy もしない — 見た目と clipboard を一致させる (#67)。
            if layout.no_select || idx < start.0 || idx > end.0 {
                continue;
            }
            let (b0, b1) = if idx == start.0 && idx == end.0 {
                (start.1, end.1)
            } else if idx == start.0 {
                (start.1, layout.content.len())
            } else if idx == end.0 {
                (0, end.1)
            } else {
                (0, layout.content.len())
            };
            // safety: char boundary 修正 (cosmic-text の byte 位置は概ね合うが念のため)。
            let mut a = b0.min(layout.content.len());
            let mut b = b1.min(layout.content.len());
            while a > 0 && !layout.content.is_char_boundary(a) {
                a -= 1;
            }
            while b > 0 && b <= layout.content.len() && !layout.content.is_char_boundary(b) {
                b -= 1;
            }
            if a >= b {
                continue;
            }
            let piece = &layout.content[a..b];

            // Geometry of just the glyphs inside the selected byte range.
            let sel_hits = layout
                .hits
                .iter()
                .filter(|h| h.byte_start >= a && h.byte_start < b);
            let mut y = f32::INFINITY;
            let mut x0 = f32::INFINITY;
            let mut x1 = f32::NEG_INFINITY;
            let mut adv = 0.0_f32;
            let mut any = false;
            for h in sel_hits {
                any = true;
                y = y.min(h.y);
                x0 = x0.min(h.x);
                x1 = x1.max(h.x + h.w);
                adv = adv.max(h.w);
            }

            if any {
                if let Some((py, px_end, padv)) = prev {
                    if (y - py).abs() > 1.0 {
                        out.push('\n'); // dropped to a new visual row
                    } else {
                        // 同じ行の別の要素の間 (unit = 広い方の字の幅)。
                        //
                        // - 詰まっている (字 1 つの半分未満) → 何も入れない。1 字ずつ
                        //   別の要素にした並び (1 マス 1 要素の格子) が語のまま続く
                        // - 字 1 つぶん前後 → 空白 1 つ (語の間)
                        // - それより離れている → **タブ** (#111)。表の列・「項目名 ─ 値」
                        //   の行は、表計算に貼ると列に分かれる。以前は空白の連なり
                        //   (`会員番号                    C00001000`) になっていた。
                        // 広い方の字で測る — 狭い字 ("i" "," "1") を基準にすると、
                        // ふつうの隙間 (8px) でも 1.5 字を越えてタブになる。
                        let unit = padv.max(adv).max(1.0);
                        let gap = (x0 - px_end) / unit;
                        if gap >= 1.5 {
                            out.push('\t');
                        } else if gap >= 0.5 {
                            out.push(' ');
                        }
                    }
                }
                prev = Some((y, x1, adv));
                let y1 = layout
                    .hits
                    .iter()
                    .filter(|h| h.byte_start >= a && h.byte_start < b)
                    .fold(y, |m, h| m.max(h.y + h.h));
                pieces.push(sabitori_core::SelectedPiece {
                    owner: layout.owner.clone(),
                    content: layout.content.clone(),
                    range: a..b,
                    rect: sabitori_core::Rect::new(x0, y, x1 - x0, y1 - y),
                });
            }
            out.push_str(piece);
        }
        if out.is_empty() {
            None
        } else {
            Some(sabitori_core::SelectedText { pieces, text: out })
        }
    }

    /// 選択範囲をアプリと揃える (#107)。描くたびに、文字の配置が決まった後で呼ぶ。
    ///
    /// - アプリが [`DeclarativeApp::take_clear_text_selection`] で消すよう頼んで
    ///   いれば消す
    /// - 範囲が前に渡したものと変わっていれば `on_selection_changed` を呼ぶ
    fn sync_selection(
        app: &mut A,
        selection: &mut Option<TextSelection>,
        selecting: &mut bool,
        text_layouts: &[crate::bridge::TextHitLayout],
        snapshot: &mut Option<sabitori_core::SelectedText>,
    ) -> bool {
        if app.take_clear_text_selection() {
            *selection = None;
            *selecting = false;
        }
        let now = Self::selection_snapshot_of(selection.as_ref(), text_layouts);
        if now == *snapshot {
            return false;
        }
        *snapshot = now;
        app.on_selection_changed(snapshot.as_ref());
        true
    }

    /// View 切替 (list → article 等) で selection が指してる text 要素の content
    /// が別物に変わっていたら selection を clear する。 text_idx が新しい text
    /// 要素を指してしまうと、 関係ないテキストの一部が highlight されるバグの
    /// 原因になる。 anchor / head の snapshot と現在の text_layouts を照合。
    fn invalidate_stale_selection(
        selection: &mut Option<TextSelection>,
        selecting: &mut bool,
        text_layouts: &[crate::bridge::TextHitLayout],
    ) {
        let Some(sel) = selection.as_ref() else { return };
        let lookup = |idx: usize| -> Option<&str> {
            text_layouts.iter().find(|l| l.text_idx == idx).map(|l| &*l.content)
        };
        let anchor_ok = lookup(sel.anchor.0).is_some_and(|c| c == &*sel.anchor_content);
        let head_ok = lookup(sel.head.0).is_some_and(|c| c == &*sel.head_content);
        if !anchor_ok || !head_ok {
            *selection = None;
            *selecting = false;
        }
    }

    /// Recolor glyph instances that sit inside any selection rect to `fg`, so
    /// selected text stays readable over the highlight. Geometric test (a glyph's
    /// center inside a rect) rather than index-matching, because glyph instances
    /// and hit boxes aren't 1:1 — a blank glyph (space) yields a hit but no
    /// instance, so `glyphs[i]` doesn't line up with `hits[i]`.
    fn recolor_selected_glyphs(
        glyphs: &mut [sabitori_text::GlyphInstance],
        sel_rects: &[sabitori_gpu::RectInstance],
        fg: [f32; 4],
    ) {
        if sel_rects.is_empty() {
            return;
        }
        for g in glyphs.iter_mut() {
            let cx = g.position[0] + g.size[0] * 0.5;
            let cy = g.position[1] + g.size[1] * 0.5;
            let inside = sel_rects.iter().any(|r| {
                let [x, y, w, h] = r.rect;
                cx >= x && cx <= x + w && cy >= y && cy <= y + h
            });
            if inside {
                g.color = fg;
            }
        }
    }

    /// Selection ハイライト用の RectInstance を返す。 render path で renderer
    /// が mutable borrow されている都合上 self を取らない静的 helper にしてある。
    /// `bg` は選択背景色 (app の `selection_style()` 由来、 未指定なら system blue)。
    fn compute_selection_rects(
        selection: Option<&TextSelection>,
        text_layouts: &[crate::bridge::TextHitLayout],
        bg: sabitori_core::Color,
    ) -> Vec<sabitori_gpu::RectInstance> {
        let Some(sel) = selection else { return Vec::new() };
        if sel.is_empty() {
            return Vec::new();
        }
        let (start, end) = sel.range_normalized();
        let color = bg;
        let mut out: Vec<sabitori_gpu::RectInstance> = Vec::new();
        for layout in text_layouts {
            let idx = layout.text_idx;
            // anchor/head には決してならないが、 選択範囲に**挟まれる**ことはある。
            // 塗りからも外さないと、 選択できない label が選択済みに見える (#67)。
            if layout.no_select || idx < start.0 || idx > end.0 {
                continue;
            }
            let (b0, b1) = if idx == start.0 && idx == end.0 {
                (start.1, end.1)
            } else if idx == start.0 {
                (start.1, usize::MAX)
            } else if idx == end.0 {
                (0, end.1)
            } else {
                (0, usize::MAX)
            };
            // 同じ line_index の hit をまとめて 1 rect にする。
            use std::collections::BTreeMap;
            let mut by_line: BTreeMap<u32, (f32, f32, f32, f32)> = BTreeMap::new();
            for hit in &layout.hits {
                if hit.byte_end <= b0 || hit.byte_start >= b1 {
                    continue;
                }
                let entry = by_line
                    .entry(hit.line_index)
                    .or_insert((hit.x, hit.y, hit.x + hit.w, hit.y + hit.h));
                entry.0 = entry.0.min(hit.x);
                entry.1 = entry.1.min(hit.y);
                entry.2 = entry.2.max(hit.x + hit.w);
                entry.3 = entry.3.max(hit.y + hit.h);
            }
            for (_, (x0, y0, x1, y1)) in by_line {
                out.push(sabitori_gpu::RectInstance {
                    rect: [x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0)],
                    corner_radii: [0.0; 4],
                    fill_color: color.to_array(),
                    border_color: [0.0; 4],
                    border_width: 0.0,
                    gradient_angle: 0.0,
                    rotation: 0.0,
                    _pad0: 0.0, paint: [0.0; 4], grain: [0.0; 4],
                    shadow_color: [0.0; 4],
                    shadow_offset: [0.0; 2],
                    shadow_params: [0.0; 2],
                    gradient_end_color: [0.0; 4],
                    clip_rect: layout
                        .clip_rect
                        .map(|c| [c.origin.x, c.origin.y, c.size.width, c.size.height])
                        .unwrap_or([0.0; 4]),
                });
            }
        }
        out
    }
    /// カーソル (x,y) が in-body リンク範囲上なら `(id, tooltip)` を返す。glyph の
    /// 実 hitbox への厳密内包判定 (hit_test_text の snap と違い、範囲外の近接では None)。
    fn link_at(&self, x: f32, y: f32) -> Option<(String, Option<String>)> {
        for layout in &self.text_layouts {
            let Some(ranges) = layout.link_ranges.as_ref() else { continue };
            if let Some(c) = layout.clip_rect
                && (x < c.origin.x
                    || x > c.origin.x + c.size.width
                    || y < c.origin.y
                    || y > c.origin.y + c.size.height)
                {
                    continue;
                }
            for hit in &layout.hits {
                if x >= hit.x && x < hit.x + hit.w && y >= hit.y && y < hit.y + hit.h {
                    for r in ranges {
                        if hit.byte_start >= r.start && hit.byte_end <= r.end {
                            return Some((r.id.clone(), r.tooltip.clone()));
                        }
                    }
                }
            }
        }
        None
    }

    /// 修飾キーの状態を更新し、**変化後**の値をアプリへ配る。
    ///
    /// 状態を先に書き換えてから配るのが要点。`KeyInput` に載る `self.modifiers` は
    /// 修飾キー自身のイベントでは変化前を指す — macOS の winit は `flagsChanged:` で
    /// `KeyboardInput` を先に、`ModifiersChanged` を後に積むためで、⇧の押下イベントは
    /// `shift: false` を、解放イベントは `shift: true` を載せて届く。
    /// [`InputEvent::ModifiersChanged`] だけが変化そのものを正しく伝える。
    pub(crate) fn set_modifiers(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.app.on_input(&InputEvent::ModifiersChanged(modifiers));
    }

    /// 押下対象の解決。 実体は [`crate::runtime_shared::hit_id_at`]。
    fn hit_id_at(&self, x: f32, y: f32) -> Option<String> {
        let build = self.last_build.as_ref()?;
        crate::runtime_shared::hit_id_at(build, x, y)
    }

    /// `(x, y)` が窓の縁の持ち手 ([`DeclarativeApp::resize_handles`]) のどれに当たるか。
    /// 頼まれていない・フルスクリーン中なら `None`。
    fn resize_edge_at(&self, x: f32, y: f32) -> Option<crate::ResizeEdge> {
        let handles = self.app.resize_handles()?;
        #[cfg(not(target_arch = "wasm32"))]
        if self.window.as_ref().is_some_and(|w| w.fullscreen().is_some()) {
            return None;
        }
        crate::window_resize::edge_at(handles, x, y, self.last_viewport_w, self.last_viewport_h)
    }

    /// `(x, y)` で押下を受ける最前面の領域が、窓のつかみどころ (`.window_drag()`) か。
    /// 中の押せる物 (タブ等) や手前の層 (menu・modal) が上に居れば、そちらが先に当たる。
    fn window_drag_at(&self, x: f32, y: f32) -> bool {
        self.last_build
            .as_ref()
            .and_then(|b| crate::runtime_shared::press_hit(b, sabitori_core::Point::new(x, y)))
            .is_some_and(|h| h.window_drag)
    }

    /// 信号ボタンの場所 ([`ViewContext::window_controls`])。macOS で
    /// [`Titlebar::Unified`] にしていて、フルスクリーンでないときだけ
    /// ([`Titlebar::Custom`] はボタンを消すので常に `None`)。
    fn window_controls(&self) -> Option<sabitori_core::Rect> {
        if !cfg!(target_os = "macos") {
            return None;
        }
        if self.window.as_ref().is_some_and(|w| w.fullscreen().is_some()) {
            return None;
        }
        self.app.titlebar().window_controls()
    }

    /// 窓の今の状態 ([`ViewContext::window_state`])。Harness が上書きしていればそれ。
    fn window_state(&self) -> WindowState {
        if let Some(state) = self.window_state_override {
            return state;
        }
        self.window
            .as_deref()
            .map_or_else(WindowState::default, crate::titlebar::window_state)
    }

    /// `id` の要素に付いた窓の操作 (`.window_action(..)`)。
    fn window_action_of(&self, id: &str) -> Option<WindowAction> {
        self.last_build
            .as_ref()?
            .hit_regions
            .iter()
            .filter(|r| r.id.as_deref() == Some(id))
            .find_map(|r| r.window_action)
    }

    /// 利用者が閉じようとした。アプリが断らなければ閉じる (`closed`)。閉じたら `true`。
    pub(crate) fn request_close(&mut self, reason: CloseReason) -> bool {
        if self.app.on_close_requested(reason) {
            self.closed = true;
        }
        self.closed
    }

    /// 窓の操作をこの窓に掛ける。閉じるは OS の閉じるボタンと同じ道 (`request_close`)。
    /// 窓の無い Harness では掛けずに残す ([`crate::testing::Harness::take_window_action`])。
    fn apply_window_action(&mut self, action: WindowAction) {
        if action == WindowAction::Close && !self.request_close(CloseReason::Window) {
            return;
        }
        match self.window.as_deref() {
            Some(window) => crate::titlebar::perform_action(window, action),
            None => self.window_action = Some(action),
        }
    }

    /// ポインタ直下のホバー / tooltip / cursor を引き直し、変化をアプリへ通知する。
    /// 解決そのものは [`crate::runtime_shared::resolve_hover`]（scene ランタイムと
    /// 共通）で、ここが足すのは本文中リンクの上書きだけ。
    pub(crate) fn update_hover(&mut self) {
        if let Some(edge) = self.resize_edge_at(self.mouse_x, self.mouse_y) {
            self.tooltip_state.on_hover_change(None, None, self.mouse_x, self.mouse_y);
            if self.hovered_id.is_some() {
                self.app.on_hover_change(None);
            }
            self.hovered_id = None;
            self.apply_cursor(Some(edge.cursor()));
            self.push_ui_capture();
            return;
        }
        let mut hit = self
            .last_build
            .as_ref()
            .map(|b| crate::runtime_shared::resolve_hover(b, self.mouse_x, self.mouse_y))
            .unwrap_or_default();
        // 本文中リンク上なら tooltip=リンクの preview、cursor=pointer に上書き
        // （hit_regions は本文段落を hoverable にしないので link_at で別途拾う）。
        // ここだけが scene ランタイムとの差 — あちらにテキスト選択層は無い。
        if let Some((link_id, tip)) = self.link_at(self.mouse_x, self.mouse_y) {
            hit.hovered_id = Some(link_id);
            hit.tooltip = tip.or(hit.tooltip);
            hit.cursor = Some(sabitori_core::Cursor::Pointer);
        }

        // Feed tooltip state
        self.tooltip_state.on_hover_change(
            hit.hovered_id.as_deref(),
            hit.tooltip.as_deref(),
            self.mouse_x,
            self.mouse_y,
        );
        if self.hovered_id != hit.hovered_id {
            self.app.on_hover_change(hit.hovered_id.as_deref());
        }
        self.hovered_id = hit.hovered_id;
        self.apply_cursor(hit.cursor);
        self.push_ui_capture();
    }

    /// [`DeclarativeApp::desired_focus`] を `focused_id` へ当てる。
    ///
    /// 実装は [`crate::runtime_shared::apply_desired_focus`] — scene_app と
    /// 共有する。 掴んだら `wants_keyboard` も変わるので capture を押し直す。
    pub(crate) fn apply_desired_focus(&mut self) {
        if let Some(once) = self.app.take_focus_once() {
            self.pending_focus_once = Some(once);
        }
        if crate::runtime_shared::apply_desired_focus(
            &self.app,
            &mut self.focused_id,
            &mut self.pending_focus_once,
        ) {
            self.push_ui_capture();
        }
    }

    /// Recompute the [`UiCapture`] snapshot and push it to the app when it
    /// changed. Called after hover / focus / drag state transitions so a
    /// scene-hosting app always has a current view of "does the UI want
    /// this input?" before the next raw event arrives.
    fn push_ui_capture(&mut self) {
        crate::runtime_shared::push_ui_capture(
            self.last_build.as_ref(),
            self.mouse_x,
            self.mouse_y,
            self.drag_manager.is_active(),
            self.focused_id.is_some(),
            &mut self.last_capture,
            &mut self.app,
        );
    }

    /// 解決した cursor を OS へ送る。 dedup も winit へのマッピングも
    /// [`crate::runtime_shared::apply_cursor`] に集約 — マッピング表が 2 つあると、
    /// `Cursor` に variant を足した時に片方だけ忘れられる。
    fn apply_cursor(&mut self, cursor: Option<sabitori_core::Cursor>) {
        crate::runtime_shared::apply_cursor(self.window.as_ref(), &mut self.last_cursor, cursor);
    }

    /// Dispatch winit events for an extra window: resize / redraw, keys
    /// (forwarded to the primary), and the pointer — hover, managed
    /// scroll and grabbed bars run through the extra's own
    /// [`ExtraPointer`](crate::extra_pointer::ExtraPointer); clicks,
    /// unconsumed wheel and trackpad pinch reach the app as [`ExtraInput`].
    fn handle_extra_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            // 別窓はアプリが `extra_windows()` で宣言している物なので、ランタイムが勝手に
            // 1 枚だけ消すと食い違う。持ち主の主窓ごと閉じる (窓が 1 つなら今までどおり終わる)。
            WindowEvent::CloseRequested => self.closed = true,
            WindowEvent::Resized(size) => {
                if let Some(extra) = self.extras.get_mut(&id) {
                    let scale = extra.window.scale_factor();
                    extra.renderer.resize(size.width, size.height, scale);
                    #[cfg(not(target_arch = "wasm32"))]
                    if extra.scene_3d {
                        let ctx = extra.renderer.gpu_context();
                        let key = extra.key.clone();
                        self.app.on_resize_extra_scene(&key, &ctx);
                    }
                    if let Some(extra) = self.extras.get(&id) {
                        extra.window.request_redraw();
                        // アプリにも知らせる (人が変えた大きさを覚える、中身を描き直す等)。
                        let key = extra.key.clone();
                        let logical = size.to_logical::<f32>(extra.window.scale_factor());
                        self.app.on_extra_input(
                            &key,
                            ExtraInput::Resized { width: logical.width, height: logical.height },
                        );
                        self.dirty = true;
                    }
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(extra) = self.extras.get_mut(&id) {
                    let size = extra.window.inner_size();
                    let scale = extra.window.scale_factor();
                    extra.renderer.resize(size.width, size.height, scale);
                    #[cfg(not(target_arch = "wasm32"))]
                    if extra.scene_3d {
                        let ctx = extra.renderer.gpu_context();
                        let key = extra.key.clone();
                        self.app.on_resize_extra_scene(&key, &ctx);
                    }
                    if let Some(extra) = self.extras.get(&id) {
                        extra.window.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.redraw_extra(id);
            }
            // キーは主窓と同じ道へ。別窓を押して焦点が移っても、主窓のショートカット
            // (Space / Esc / 矢印) がそのまま効くように。
            WindowEvent::KeyboardInput { .. }
            | WindowEvent::ModifiersChanged(_)
            | WindowEvent::Ime(_) => {
                if let Some(primary) = self.window.as_ref().map(|w| w.id()) {
                    self.window_event(event_loop, primary, event);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(extra) = self.extras.get_mut(&id) {
                    // 縁の持ち手を引っぱっている間は窓の枠だけ動かす (主窓と同じ)。
                    #[cfg(target_os = "macos")]
                    if let Some(drag) = extra.resize.as_ref() {
                        crate::window_resize::update(&extra.window, drag);
                        return;
                    }
                    let s = extra.window.scale_factor() as f32;
                    let (x, y) = (position.x as f32 / s, position.y as f32 / s);
                    // 持ち手の上では下の物はホバーせず、大きさ変えの矢印 (主窓と同じ)。
                    let repaint = match extra.resize_edge_at(x, y) {
                        Some(edge) => extra.pointer.over_handle(x, y, edge.cursor()),
                        None => extra.pointer.moved(extra.last_build.as_ref(), x, y),
                    };
                    if repaint {
                        extra.window.request_redraw();
                    }
                    crate::runtime_shared::apply_cursor(
                        Some(&extra.window),
                        &mut extra.last_cursor,
                        extra.pointer.cursor,
                    );
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if let Some(extra) = self.extras.get_mut(&id) {
                    if extra.pointer.left() {
                        extra.window.request_redraw();
                    }
                    // 外では OS がカーソルを持つ。戻ってきたら送り直す。
                    extra.last_cursor = None;
                }
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let shift = self.modifiers.shift;
                let Some(extra) = self.extras.get_mut(&id) else { return };
                let (dx, dy, precise) = crate::input_router::wheel_delta_px(delta);
                let phase = crate::input_router::wheel_phase(phase);
                // カーソルの下の管理スクロールが先 (主窓と同じ)。受けなければアプリへ。
                if extra.pointer.wheel(extra.last_build.as_ref(), (dx, dy), precise, phase, shift) {
                    extra.window.request_redraw();
                    return;
                }
                let key = extra.key.clone();
                let (x, y) = extra.pointer.mouse;
                let modifiers = self.modifiers;
                self.app.on_extra_input(&key, ExtraInput::Wheel { dx, dy, x, y, modifiers });
                self.dirty = true;
                self.request_redraw_all();
            }
            // トラックパッドのピンチ。主窓と同じく増分を累積倍率に直して渡す。
            WindowEvent::PinchGesture { delta, phase, .. } => {
                let Some(extra) = self.extras.get_mut(&id) else { return };
                let key = extra.key.clone();
                let (x, y) = extra.pointer.mouse;
                // 終わりは無条件に通す (始まっていれば)。
                if matches!(
                    phase,
                    winit::event::TouchPhase::Ended | winit::event::TouchPhase::Cancelled
                ) {
                    if extra.pinch.take().is_some() {
                        self.app.on_extra_input(&key, ExtraInput::PinchEnd);
                        self.dirty = true;
                        self.request_redraw_all();
                    }
                    return;
                }
                // `Started` を取りこぼしても始められるように (主窓と同じ)。
                let started = extra.pinch.is_none();
                let pinch = extra
                    .pinch
                    .get_or_insert_with(crate::input_router::TrackpadPinch::started);
                let scale = if matches!(phase, winit::event::TouchPhase::Started) {
                    None
                } else {
                    pinch.apply(delta)
                };
                if started {
                    self.app.on_extra_input(&key, ExtraInput::PinchStart { x, y });
                }
                if let Some(scale) = scale {
                    self.app.on_extra_input(&key, ExtraInput::Pinch { scale, x, y });
                }
                self.dirty = true;
                self.request_redraw_all();
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Left,
                ..
            } => {
                let Some(extra) = self.extras.get_mut(&id) else { return };
                let (x, y) = extra.pointer.mouse;
                // 縁の持ち手が一番先 (主窓と同じ — OS の縁と同じく、下の部品より手前)。
                // 押下は窓が引き取り、アプリにも要素にも渡さない。
                if let Some(edge) = extra.resize_edge_at(x, y) {
                    // macOS は OS に頼めないので、押した所から自分で引っぱる
                    #[cfg(target_os = "macos")]
                    {
                        extra.resize = crate::window_resize::begin(&extra.window, edge);
                    }
                    #[cfg(not(target_os = "macos"))]
                    crate::window_resize::start_os_resize(&extra.window, edge);
                    return;
                }
                // 次が帯 (主窓と同じ — 帯は中身の上に重なっている)。
                if extra.pointer.grab_bar(extra.last_build.as_ref()) {
                    extra.window.request_redraw();
                    return;
                }
                let key = extra.key.clone();
                let pt = sabitori_core::Point::new(x, y);
                // 窓のつかみどころ (`.window_drag()`) の空いた所なら、主窓と同じく
                // 押下は窓が引き取る (OS に窓を動かさせる)。アプリには渡さない。
                // 判定は主窓と同じ 1 本 (`press_hit`)。無効な要素は `Click` を鳴らさない。
                let press = extra.last_build.as_ref().and_then(|b| crate::runtime_shared::press_hit(b, pt));
                if press.as_ref().is_some_and(|h| h.window_drag) {
                    extra.window.drag_window().ok();
                    return;
                }
                let hit = press.as_ref().and_then(|h| h.click.clone());
                // 窓の操作ボタン (`.window_action(..)`) なら、その別窓に掛ける。閉じるは
                // OS の閉じるボタン (`CloseRequested`) と同じく主窓ごと — 別窓を 1 枚だけ
                // 消すのは、アプリが `Click` を受けて `extra_windows()` から外す。
                let action = press.as_ref().and_then(|h| h.window_action);
                match action {
                    Some(WindowAction::Close) => self.closed = true,
                    Some(action) => crate::titlebar::perform_action(&extra.window, action),
                    None => {}
                }
                // 離すまで `.active()` の見た目にする。
                extra.pointer.pressed = hit.clone();
                self.app.on_extra_input(&key, ExtraInput::Click { id: hit, x, y });
                self.dirty = true;
                self.request_redraw_all();
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Released,
                button: winit::event::MouseButton::Left,
                ..
            } => {
                let Some(extra) = self.extras.get_mut(&id) else { return };
                // 縁の持ち手を離した。押下はアプリに渡していないので、離しも渡さない。
                #[cfg(target_os = "macos")]
                if extra.resize.take().is_some() {
                    return;
                }
                if extra.pointer.release() {
                    extra.window.request_redraw();
                }
            }
            _ => {}
        }
    }

    /// 主窓と別窓をまとめて描き直す (別窓の入力でアプリの状態が変わったとき)。
    fn request_redraw_all(&self) {
        if let Some(w) = self.window.as_ref() {
            w.request_redraw();
        }
        for extra in self.extras.values() {
            extra.window.request_redraw();
        }
    }

    /// Build + draw a single extra window. Mirrors the non-overlay
    /// branch of the primary's RedrawRequested handler. The `ViewContext`
    /// carries the extra's own hover / pointer / managed scroll; focus,
    /// tooltip and drag stay with the primary.
    fn redraw_extra(&mut self, id: WindowId) {
        // We need both `&mut extra` and `&self.app` simultaneously.
        // Pull the extra out by detaching pieces we own (renderers
        // implement no Drop side-effects we care about) so the borrow
        // checker stays happy.
        let Some(extra) = self.extras.get_mut(&id) else { return; };

        let scale = extra.renderer.scale_factor;
        let w = ((extra.renderer.surface_config.width as f32 / scale) * 0.5).floor() * 2.0;
        let h = ((extra.renderer.surface_config.height as f32 / scale) * 0.5).floor() * 2.0;

        // Drain image fetch results so the extra's view sees ready
        // images this frame, identical to the primary path.
        crate::image_runtime::drain_pending(
            &self.image_cache,
            &self.image_pending,
        );

        let mono_advance = extra
            .text_renderer
            .measure_text("0000000000", 100.0, false, true, None, None, None, sabitori_core::Typography::default())
            .size
            .width
            / 1000.0;
        // 計測器を先に作り、 `ViewContext` に差してから view を呼ぶ。 以前は
        // view のあとで作っていたが、 それだとアプリが実フォント計測に触れない
        // (issue #15)。 `extra.text_renderer` の可変借用を後段の
        // `OrderedFrame::extract` に返すため、 ブロックで閉じる。
        // `view_for` が見る管理スクロールの寸法。組んだ後に測れた寸法と比べる (#99)。
        let seen = extra.pointer.scroll_info();
        let (root, build_result, relayout) = {
            let measurer = crate::bridge::TextRendererMeasurer::new(
                &mut extra.text_renderer,
                &extra.measure_cache,
            );
            let ctx = ViewContext {
                width: w,
                height: h,
                safe_area: sabitori_window::safe_area(&extra.window),
                // 別窓は標準のタイトルバーのまま (`titlebar()` は主窓だけ)。
                window_controls: None,
                window_state: crate::titlebar::window_state(&extra.window),
                hovered: extra.pointer.hovered.clone(),
                // 焦点は主窓が持つ (キーは主窓の道へ流れる)。
                focused: None,
                mouse_x: extra.pointer.mouse.0,
                mouse_y: extra.pointer.mouse.1,
                shift_held: self.modifiers.shift,
                cmd_held: self.modifiers.meta,
                scroll_states: seen.clone(),
                tooltip: None,
                drag: None,
                textures: Default::default(),
                theme: self.app.theme(),
                presence: std::collections::HashMap::new(),
                images: Some(self.image_ctx.clone()),
                scale_factor: scale,
                mono_advance,
                measurer: Some(&measurer),
                managed: Default::default(),
                actions: Default::default(),
                // 選択は主窓の文字だけが持つ。別窓の view からも読めるように同じものを渡す。
                text_selection: self.selection_snapshot.clone(),
                checks: crate::mistakes::MistakeLog::checks::<A>(),
            };
            let mut root = crate::hot_reload::call(|| self.app.view_for(&extra.key, &ctx));
            // 区分はその窓の幅で決める (#97)。
            sabitori_core::element::apply_size_rules(&mut root, w);
            self.mistakes.note(&ctx.checks, &[&root]);
            // hover / active の見た目、管理スクロールの位置、帯の色 (主窓と同じ並び)。
            extra.pointer.before_build(&mut root, &ctx.theme);
            let built = build_tree_measured(&root, w, h, &measurer);
            let relayout = extra.pointer.after_build(&built, &seen);
            (root, built, relayout)
        };
        let _ = &root;
        // 測れた寸法が `view_for` の見たものと違えば、もう 1 枚 (主窓の #99 と同じ)。
        if relayout {
            extra.window.request_redraw();
        }
        let mut build_result = build_result;
        // はみ出しの目印 (#95)。地の上 (= 書いた物の後ろ) に積む。
        self.overflow_debug.flag_on_top(&mut build_result);
        #[cfg(target_os = "macos")]
        extra.backdrop_views.sync(&extra.window, &build_result.backdrops);

        // 主窓と同じく**木の順に** 1 つのパスで描く (層 0 → 上げた層 → 上掛け)。
        // 以前は層を寄せて種類ごとにまとめて描き、上掛け (`.overlay()`) は描いていなかった。
        let mut lists: Vec<(&sabitori_core::render_list::RenderList, bool)> =
            vec![(&build_result.render_list, false)];
        lists.extend(build_result.layer_lists.iter().map(|(_, l)| (l, false)));
        lists.push((&build_result.overlay_list, false));
        let mut frame = OrderedFrame::extract(&lists, &mut extra.text_renderer);
        extra.last_build = Some(build_result);

        let device = extra.renderer.device.clone();
        let queue = extra.renderer.queue.clone();
        let mut r = UiRenderers {
            images: Some(&mut extra.image_renderer),
            rings: Some(&mut extra.ring_renderer),
            lines: Some(&mut extra.line_renderer),
            text: &mut extra.text_renderer,
            groups: Some(&mut extra.group_renderer),
            fills: Some(&mut extra.fill_renderer),
        };
        let renderer = &mut extra.renderer;
        frame.upload(renderer, &mut r, &device, &queue);

        // 3D シーンは native だけ (wasm では scene_3d の別窓を作れない)。
        #[cfg(not(target_arch = "wasm32"))]
        if extra.scene_3d {
            let key = extra.key.clone();
            let app = &mut self.app;
            let _ = renderer.render_scene_then_frame(
                |scene_ctx| app.render_extra_scene(&key, scene_ctx),
                |pass, gpu| frame.draw(gpu, &r, pass),
            );
            return;
        }
        let _ = renderer.render_frame(|pass, gpu| frame.draw(gpu, &r, pass));
    }
}

/// Run a declarative app.
pub fn run_declarative<A: DeclarativeApp + 'static>(app: A) {
    run_with(app, None);
}

/// 宣言的ランタイムを回す (native)。`scene` を渡すと主窓に 3D シーンを描く
/// ([`crate::run_scene`])。
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn run_with<A: DeclarativeApp + 'static>(
    app: A,
    scene: Option<std::rc::Rc<dyn crate::scene_app::SceneDriver<A>>>,
) {
    sabitori_window::background::init_logging();

    let event_loop = sabitori_window::background::build_event_loop();

    // ホットリロードの受け口 (feature = "hot-reload" のときだけ中身がある)。
    // パッチは別スレッドで着弾するので、proxy 経由でループを起こして描き直す。
    let proxy = event_loop.create_proxy();
    crate::hot_reload::init(move || {
        let _ = proxy.send_event(());
    });
    // `sabitori::wake` の届け先。
    crate::wake::install(event_loop.create_proxy());

    // Finder / `open -a` から渡されたパスと、開き直されたことの受け口。delegate が張られた後
    // (= event loop を作った後) で、起動処理が走る前 (= run_app の前) に仕込む。
    #[cfg(target_os = "macos")]
    {
        let proxy = event_loop.create_proxy();
        crate::macos_open::install(move || {
            let _ = proxy.send_event(());
        });
        // ⌘Q などの「終了」を、終わる前にアプリへ聞く。
        let proxy = event_loop.create_proxy();
        crate::macos_quit::install(move || {
            let _ = proxy.send_event(());
        });
    }

    let mut host = Host::new(app, scene);
    event_loop.run_app(&mut host).unwrap();
}

/// 宣言的ランタイムを回す (WASM)。`scene` は native 版と同じ。
#[cfg(target_arch = "wasm32")]
pub(crate) fn run_with<A: DeclarativeApp + 'static>(
    app: A,
    scene: Option<std::rc::Rc<dyn crate::scene_app::SceneDriver<A>>>,
) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use winit::event::StartCause;
    use winit::event_loop::EventLoop;

    console_error_panic_hook::set_once();
    // ホスト側が既に logger を張っていることがある。`init_with_level` はその場合 Err を
    // 返すので、`expect` せず譲る (native 側の `try_init` と同じ方針)。
    let _ = console_log::init_with_level(log::Level::Info);

    let mut first = AppState::new(app);
    first.scene = scene;
    let state = Rc::new(RefCell::new(first));

    struct WasmHandler<A: DeclarativeApp> {
        inner: Rc<RefCell<AppState<A>>>,
        renderer_init_started: bool,
    }

    impl<A: DeclarativeApp + 'static> ApplicationHandler for WasmHandler<A> {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            {
                let s = self.inner.borrow();
                if s.window.is_some() { return; }
            }

            let (w, h) = self.inner.borrow().app.size();
            let title = self.inner.borrow().app.title().to_string();
            let attrs = WindowAttributes::default()
                .with_title(title)
                .with_inner_size(winit::dpi::LogicalSize::new(w, h));
            let window = Arc::new(event_loop.create_window(attrs).unwrap());

            // Attach canvas to DOM
            {
                use winit::platform::web::WindowExtWebSys;
                let canvas = window.canvas().expect("Failed to get canvas");
                canvas.set_id("sabitori-canvas");
                canvas.style().set_css_text("width: 100%; height: 100%; display: block;");
                let doc = web_sys::window().unwrap().document().unwrap();
                doc.body().unwrap().append_child(&canvas).unwrap();
            }

            {
                let mut s = self.inner.borrow_mut();
                s.app.set_window(window.clone());
                s.window = Some(window.clone());
            }

            if !self.renderer_init_started {
                self.renderer_init_started = true;
                let inner = Rc::clone(&self.inner);
                wasm_bindgen_futures::spawn_local(async move {
                    // **落ちずに理由を画面へ** (#82)。canvas が真っ白なまま
                    // console にしか出ない状態だと、利用者は何が起きたか
                    // 分からない (GPU が無い環境では実際に起きる — #72)。
                    let mut gpu = match GpuRenderer::try_new_async_with_alpha(
                        window.clone(),
                        false,
                    )
                    .await
                    {
                        Ok(gpu) => gpu,
                        Err(e) => {
                            crate::web_error::show(&format!(
                                "画面を表示できませんでした。\n{e}"
                            ));
                            return;
                        }
                    };
                    // Fix initial 1x1 canvas size. 大きさは winit の値ではなく
                    // CSS × DPR から取る (#89)。
                    let size = sabitori_window::surface_size(&window, window.inner_size());
                    if size.width > 1 && size.height > 1 {
                        gpu.resize(size.width, size.height, window.scale_factor());
                    }
                    let mut s = inner.borrow_mut();
                    // 3D シーン (`run_scene`): 深度を用意してからパイプラインを作らせる。
                    if let Some(scene) = s.scene.clone() {
                        gpu.create_depth_texture();
                        scene.setup(&mut s.app, &gpu.gpu_context());
                    }
                    // DOM の橋渡し (IME / History) が 1 フレーム起こせるように
                    // 窓を渡す。lazy_render が既定 true なので、これが無いと
                    // 積んだ入力が誰にも汲まれない。
                    crate::web_wake::set_window(window.clone());
                    let r = init_renderers(&s.app, &gpu);
                    s.renderer = Some(gpu);
                    s.text_renderer = Some(r.text);
                    s.image_renderer = Some(r.image);
                    s.ring_renderer = Some(r.rings);
                    s.line_renderer = Some(r.lines);
                    s.group_renderer = Some(r.groups);
                    s.fill_renderer = Some(r.fills);
                    log::info!("Declarative renderer ready");
                });
            }
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
            self.inner.borrow_mut().window_event(event_loop, id, event);
            // web の窓は 1 枚きり。閉じたら終わる (native の `Host` の、窓が 1 つの時と同じ)。
            if self.inner.borrow().closed {
                event_loop.exit();
            }
        }

        /// 生のマウスの動き。3D シーンのアプリ (`SceneApp::on_raw_motion`) にだけ渡る。
        fn device_event(
            &mut self,
            _event_loop: &ActiveEventLoop,
            _device_id: winit::event::DeviceId,
            event: winit::event::DeviceEvent,
        ) {
            if let winit::event::DeviceEvent::MouseMotion { delta } = event {
                self.inner.borrow_mut().raw_motion(delta.0, delta.1);
            }
        }

        fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
            self.inner.borrow_mut().new_events(event_loop, cause);
        }

        fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
            self.inner.borrow_mut().about_to_wait(event_loop);
            if self.inner.borrow().closed {
                event_loop.exit();
            }
        }
    }

    let event_loop = EventLoop::new().unwrap();
    let mut handler = WasmHandler {
        inner: state,
        renderer_init_started: false,
    };
    event_loop.run_app(&mut handler).unwrap();
}

/// Headless frame tests.
///
/// [`AppState::build_frame`] is the whole per-frame pipeline minus the GPU, and
/// [`AppState::new`] builds a state with no window and no renderers attached —
/// together they let a frame run in a plain `#[test]`, with a stub measurer
/// standing in for the text renderer. That covers the runtime behaviour that
/// used to be reachable only by launching a window and looking at it:
/// layout of the app's own tree, managed scroll registration, scroll intents,
/// and the app callbacks driven off a build.
#[cfg(test)]
mod frame_tests {
    use super::*;
    use sabitori_core::build::TextMeasure;
    use sabitori_core::{Size, TextMetrics, Typography};

    /// Deterministic stand-in for the text renderer.
    ///
    /// Real shaping depends on the fonts installed on the machine, which would
    /// make every asserted rect platform-dependent. Here each glyph is exactly
    /// `0.5 × font_size` wide and a line is `font_size` tall, so expected
    /// geometry can be written out by hand. Wrapping is not modelled — no test
    /// below depends on it.
    struct StubMeasure;

    use sabitori_core::build::{CaretPos, TextShape};

    impl TextMeasure for StubMeasure {
        fn measure(
            &self,
            content: &str,
            font_size: f32,
            _bold: bool,
            _monospace: bool,
            _font_family: Option<&str>,
            _max_width: Option<f32>,
            _max_lines: Option<u32>,
            _typo: Typography,
        ) -> TextMetrics {
            TextMetrics {
                size: Size {
                    width: content.chars().count() as f32 * font_size * 0.5,
                    height: font_size,
                },
                baseline: font_size * 0.8,
            }
        }

        fn caret_pos(&self, content: &str, byte_offset: usize, shape: TextShape<'_>) -> CaretPos {
            sabitori_core::build::approx_caret::caret_pos(content, byte_offset, shape.font_size * 0.5, shape.font_size * 1.0)
        }

        fn offset_at(&self, content: &str, point: (f32, f32), shape: TextShape<'_>) -> usize {
            sabitori_core::build::approx_caret::offset_at(content, point, shape.font_size * 0.5, shape.font_size * 1.0)
        }

        fn range_rects(
            &self,
            content: &str,
            range: (usize, usize),
            shape: TextShape<'_>,
        ) -> Vec<sabitori_core::Rect> {
            sabitori_core::build::approx_caret::range_rects(content, range, shape.font_size * 0.5, shape.font_size * 1.0)
        }
    }

    /// Records what the runtime pushed to the app, so tests can assert on the
    /// callbacks rather than on pixels.
    #[derive(Default)]
    struct RecordingApp {
        /// The element ids present in each `on_build`, one entry per call.
        builds: Vec<Vec<String>>,
        /// Absolute rect of `id` as of the most recent `on_build`.
        rects: std::collections::HashMap<String, sabitori_core::Rect>,
        /// Builds what `view` returns this frame. A closure rather than an
        /// `Element` because `Element` is deliberately not `Clone` — the
        /// runtime calls `view` fresh every frame, and so does this.
        tree: Option<Box<dyn Fn() -> Element>>,
        /// Handed to the runtime by `scroll_intents`.
        intents: Vec<ScrollIntent>,
        /// Handed to the runtime by `build_probes`.
        probes: Vec<String>,
        /// `probe_positions` as of the most recent `on_build`.
        probed: std::collections::HashMap<String, f32>,
        /// `on_input` で受けたキーイベントを (key, pressed, shift) で順に記録する。
        keys: Vec<(Key, bool, bool)>,
        /// `on_input` で受けた文字。
        chars: Vec<char>,
        /// `on_input` で受けた `ModifiersChanged` の値を順に記録する。
        modifier_changes: Vec<Modifiers>,
        /// `on_input` で受けた `PointerMoved` を (kind, x, shift) で記録する。
        moves: Vec<(PointerKind, f32, bool)>,
        /// `on_input` に届いた全イベントの種別。 `input_delivery` の宣言と
        /// 実挙動を突き合わせるのに使う。
        received: Vec<InputEventKind>,
        /// `view()` の中で `ctx.caret_x(..)` を呼んだ結果。 `view` は `&self` なので
        /// `Cell` 越しに書く。
        measured_caret: std::cell::Cell<f32>,
        /// `on_input` で常に `true` を返す (= 全イベントを消費する)。
        consume_all: bool,
        /// `view()` に渡された `ctx` が計測器を持っていたか。
        ///
        /// 値だけでは配線漏れを検出できない — StubMeasure (1 文字 = font_size*0.5) と
        /// `mono_advance` フォールバックは同じ答えを返すので、 `measurer: None` でも
        /// caret の値は一致してしまう。 有無そのものを見る必要がある。
        measurer_present: std::cell::Cell<bool>,
    }

    impl DeclarativeApp for RecordingApp {
        fn view(&self, _ctx: &ViewContext) -> Element {
            // 実フォント計測がアプリまで届いているかを毎フレーム記録する。
            self.measurer_present.set(_ctx.measurer.is_some());
            self.measured_caret
                .set(_ctx.caret_x("abcd", 2, 20.0, false));
            match &self.tree {
                Some(build) => build(),
                None => sabitori_core::div(),
            }
        }

        fn scroll_intents(&mut self) -> Vec<ScrollIntent> {
            std::mem::take(&mut self.intents)
        }

        fn build_probes(&self) -> Vec<String> {
            self.probes.clone()
        }

        fn on_input(&mut self, event: &InputEvent) -> bool {
            // 種別だけを別に貯める。 `input_delivery` の宣言が実挙動と合っているかを
            // 突き合わせるのに使う (下の declared_delivery_matches_reality)。
            self.received.push(event.kind());
            match event {
                InputEvent::KeyInput { key, pressed, modifiers } => {
                    self.keys.push((*key, *pressed, modifiers.shift));
                }
                InputEvent::CharInput(ch) => self.chars.push(*ch),
                InputEvent::ModifiersChanged(m) => self.modifier_changes.push(*m),
                InputEvent::PointerMoved { kind, position, modifiers, .. } => {
                    self.moves.push((*kind, position.x, modifiers.shift));
                }
                _ => {}
            }
            self.consume_all
        }

        fn on_build(&mut self, build: &sabitori_core::build::BuildResult) {
            let mut ids = Vec::new();
            for region in &build.hit_regions {
                if let Some(id) = &region.id {
                    ids.push(id.clone());
                    self.rects.insert(id.clone(), region.rect);
                }
            }
            self.builds.push(ids);
            self.probed = build.probe_positions.clone();
        }
    }

    /// Run one frame end to end: build the trees, then commit the main one the
    /// way the render path does once it has drawn from it.
    fn run_frame(state: &mut AppState<RecordingApp>, w: f32, h: f32) {
        let frame = state.build_frame(w, h, &StubMeasure);
        state.commit_build(frame.build_result);
    }


    /// #57: a declarative app must be handed the build it was rendered from.
    /// Before the fix `on_build` existed but nothing ever called it, so
    /// `hit_regions` was unreachable and scroll-to-element could not be written.
    #[test]
    fn commit_build_hands_hit_regions_to_the_app() {
        let mut state = AppState::new(RecordingApp {
            tree: Some(Box::new(|| {
                sabitori_core::div()
                    .p_px(20.0)
                    .child(sabitori_core::text("hello").id("label"))
            })),
            ..Default::default()
        });

        run_frame(&mut state, 400.0, 300.0);

        assert_eq!(state.app.builds.len(), 1, "on_build should fire once per committed frame");
        assert_eq!(state.app.builds[0], vec!["label".to_string()]);

        // The rect is absolute, which is the whole point — an app derives a
        // scroll target from the difference between two of these.
        let rect = state.app.rects["label"];
        assert_eq!(rect.origin.x, 20.0, "padding should offset the label");
        assert_eq!(rect.origin.y, 20.0);
        // 5 chars × the 14px default font size × 0.5 (see StubMeasure).
        assert_eq!(rect.size.width, 35.0);
    }

    /// Each committed frame is pushed, so an app can track layout over time.
    #[test]
    fn every_frame_is_pushed() {
        let mut state = AppState::new(RecordingApp {
            tree: Some(Box::new(|| {
                sabitori_core::div().child(sabitori_core::text("x").id("a"))
            })),
            ..Default::default()
        });

        run_frame(&mut state, 400.0, 300.0);
        run_frame(&mut state, 400.0, 300.0);
        run_frame(&mut state, 400.0, 300.0);

        assert_eq!(state.app.builds.len(), 3);
        assert!(state.app.builds.iter().all(|ids| ids == &vec!["a".to_string()]));
    }

    /// `build_frame` also owns the managed-scroll bookkeeping: a container that
    /// appears in the tree gets registered with its measured extents, which is
    /// what makes `scroll_intents` able to target it at all.
    /// #57 の本丸。長い一覧の**画面外**の行でも、probe に申告すれば位置が返ること。
    /// `hit_regions` は可視要素しか持たない（clip 外はゼロ矩形で捨てられる）ので、
    /// 「400 行目を先頭に持ってくる」は probe 無しには書けない。
    #[test]
    fn probes_report_offscreen_positions_that_hit_regions_drop() {
        let rows = || -> Element {
            let rows: Vec<Element> = (0..50)
                .map(|i| {
                    sabitori_core::div()
                        .id(format!("row-{i}"))
                        .h(sabitori_core::Dimension::Px(40.0))
                        .child(sabitori_core::text(format!("row {i}")))
                })
                .collect();
            sabitori_core::div()
                .scroll("pane")
                .flex_col()
                .h(sabitori_core::Dimension::Px(200.0))
                .children(rows)
        };

        // probe 無し: 画面外の行はどこにも出てこない。
        let mut bare = AppState::new(RecordingApp { tree: Some(Box::new(rows)), ..Default::default() });
        run_frame(&mut bare, 400.0, 300.0);
        assert!(
            !bare.app.builds[0].iter().any(|id| id == "row-40"),
            "row-40 is 1600px down a 200px pane — it must not be in hit_regions",
        );
        assert!(bare.app.probed.is_empty(), "no probes requested → no positions reported");

        // probe あり: 同じ行の位置が返る。
        let mut probed = AppState::new(RecordingApp {
            tree: Some(Box::new(rows)),
            probes: vec!["row-40".to_string(), "pane".to_string()],
            ..Default::default()
        });
        run_frame(&mut probed, 400.0, 300.0);

        let pane_y = *probed.app.probed.get("pane").expect("pane position");
        let row_y = *probed.app.probed.get("row-40").expect("row-40 position despite being off-screen");
        // 40 行 × 40px 下。scroll は 0 なので content 座標 = 絶対 Y の差。
        assert!(
            (row_y - pane_y - 1600.0).abs() < 0.5,
            "row-40 should sit 1600px into the content, got {}",
            row_y - pane_y,
        );
        // hit_regions 側は probe を足しても変わらない（可視のものだけ）。
        assert!(!probed.app.builds[0].iter().any(|id| id == "row-40"));
    }

    #[test]
    fn scroll_containers_are_registered_with_measured_extents() {
        let mut state = AppState::new(RecordingApp {
            tree: Some(Box::new(|| {
                let rows: Vec<Element> = (0..50)
                    .map(|i| sabitori_core::text(format!("row {i}")).id(format!("row-{i}")))
                    .collect();
                sabitori_core::div()
                    .scroll("pane")
                    .flex_col()
                    .h(sabitori_core::Dimension::Px(200.0))
                    .children(rows)
            })),
            ..Default::default()
        });

        run_frame(&mut state, 400.0, 300.0);

        let pane = state.scroll_states.get("pane").expect("pane should be registered");
        assert_eq!(pane.viewport_height, 200.0);
        assert!(
            pane.content_height > 200.0,
            "50 rows should overflow a 200px pane, got {}",
            pane.content_height,
        );
    }

    /// A scroll intent returned by the app is applied after the content extent
    /// is known, so it can be clamped against the real scrollable range.
    #[test]
    fn scroll_intents_move_managed_state() {
        let mut state = AppState::new(RecordingApp {
            tree: Some(Box::new(|| {
                let rows: Vec<Element> = (0..50)
                    .map(|i| sabitori_core::text(format!("row {i}")).id(format!("row-{i}")))
                    .collect();
                sabitori_core::div()
                    .scroll("pane")
                    .flex_col()
                    .h(sabitori_core::Dimension::Px(200.0))
                    .children(rows)
            })),
            ..Default::default()
        });

        // First frame registers the pane and measures its content.
        run_frame(&mut state, 400.0, 300.0);
        assert_eq!(state.scroll_states["pane"].scroll_y.target(), 0.0);

        state.app.intents = vec![ScrollIntent::y("pane", 120.0)];
        run_frame(&mut state, 400.0, 300.0);

        assert_eq!(state.scroll_states["pane"].scroll_y.target(), 120.0);
    }

    /// An intent past the end is clamped to the scrollable range rather than
    /// scrolling the content off-screen.
    #[test]
    fn scroll_intents_are_clamped_to_the_content() {
        let mut state = AppState::new(RecordingApp {
            tree: Some(Box::new(|| {
                let rows: Vec<Element> = (0..10)
                    .map(|i| sabitori_core::text(format!("row {i}")).id(format!("row-{i}")))
                    .collect();
                sabitori_core::div()
                    .scroll("pane")
                    .flex_col()
                    .h(sabitori_core::Dimension::Px(200.0))
                    .children(rows)
            })),
            ..Default::default()
        });

        run_frame(&mut state, 400.0, 300.0);
        state.app.intents = vec![ScrollIntent::y("pane", 100_000.0)];
        run_frame(&mut state, 400.0, 300.0);

        let pane = &state.scroll_states["pane"];
        let max = (pane.content_height - pane.viewport_height).max(0.0);
        assert_eq!(pane.scroll_y.target(), max);
    }

    /// Overlay content (`overlay_view`, tooltip, drag ghost) is laid out as its
    /// own tree against the same viewport.
    #[test]
    fn overlay_tree_is_built_separately() {
        struct WithOverlay;
        impl DeclarativeApp for WithOverlay {
            fn view(&self, _ctx: &ViewContext) -> Element {
                sabitori_core::div().child(sabitori_core::text("base").id("base"))
            }
            fn overlay_view(&self, _ctx: &ViewContext) -> Option<Element> {
                Some(sabitori_core::div().child(sabitori_core::text("menu").id("menu")))
            }
        }

        let mut state = AppState::new(WithOverlay);
        let frame = state.build_frame(400.0, 300.0, &StubMeasure);

        let base_ids: Vec<_> = frame.build_result.hit_regions.iter()
            .filter_map(|r| r.id.clone()).collect();
        assert_eq!(base_ids, vec!["base".to_string()]);

        let overlay = frame.overlay_build.expect("overlay_view returned content");
        let overlay_ids: Vec<_> = overlay.hit_regions.iter()
            .filter_map(|r| r.id.clone()).collect();
        assert!(overlay_ids.contains(&"menu".to_string()), "got {overlay_ids:?}");
    }

    /// With nothing to overlay, no second tree is built.
    #[test]
    fn no_overlay_tree_when_nothing_overlays() {
        let mut state = AppState::new(RecordingApp {
            tree: Some(Box::new(|| {
                sabitori_core::div().child(sabitori_core::text("x").id("a"))
            })),
            ..Default::default()
        });
        let frame = state.build_frame(400.0, 300.0, &StubMeasure);
        assert!(frame.overlay_build.is_none());
    }

    // -----------------------------------------------------------------
    // 押下状態 (#3)
    // -----------------------------------------------------------------

    /// 押下対象の解決 → `active_style` の畳み込み、までの配線。runtime に押下を
    /// 追う状態が無かった頃は `.active()` がどこからも読まれず、押しても何も
    /// 起きなかった。
    #[test]
    fn pressing_an_element_folds_its_active_style() {
        let tree = || {
            sabitori_core::div().child(
                sabitori_core::div()
                    .id("btn")
                    .w(sabitori_core::Dimension::Px(100.0))
                    .h(sabitori_core::Dimension::Px(40.0))
                    .active(|s| s.scale(0.5)),
            )
        };
        let mut state = AppState::new(RecordingApp {
            tree: Some(Box::new(tree)),
            ..Default::default()
        });
        run_frame(&mut state, 400.0, 300.0);

        let idle = state.app.rects["btn"];
        assert_eq!(idle.size.width, 100.0, "押していないので素の寸法");

        // 押下対象がカーソル位置から引けること (mouse_down が使う経路)。
        assert_eq!(state.hit_id_at(10.0, 10.0).as_deref(), Some("btn"));
        assert_eq!(state.hit_id_at(300.0, 200.0), None, "外は掴まない");

        // 押下中として組み直すと active_style が乗る。
        state.pressed_id = Some("btn".to_string());
        run_frame(&mut state, 400.0, 300.0);

        let pressed = state.app.rects["btn"];
        assert_eq!(pressed.size.width, 50.0, "押下で縮む");
        assert_eq!(pressed.origin.x, 25.0, "中心を軸に縮むので原点は内側へ");
    }

    /// 他の要素を押している間は畳まれない。 押下 id の取り違えは「隣のボタンが
    /// 凹む」形で出る。
    #[test]
    fn pressing_another_element_leaves_this_one_alone() {
        let mut state = AppState::new(RecordingApp {
            tree: Some(Box::new(|| {
                sabitori_core::div().child(
                    sabitori_core::div()
                        .id("btn")
                        .w(sabitori_core::Dimension::Px(100.0))
                        .h(sabitori_core::Dimension::Px(40.0))
                        .active(|s| s.scale(0.5)),
                )
            })),
            ..Default::default()
        });
        state.pressed_id = Some("someone-else".to_string());
        run_frame(&mut state, 400.0, 300.0);

        assert_eq!(state.app.rects["btn"].size.width, 100.0);
    }

    // -----------------------------------------------------------------
    // 修飾キーの観測 (#12)
    // -----------------------------------------------------------------

    /// 本題の回帰: 修飾キーの変化が**変化後**の値でアプリに届くこと。
    ///
    /// `KeyInput` に載る値は修飾キー自身のイベントでは変化前を指す（winit が
    /// macOS で `KeyboardInput` を先に、`ModifiersChanged` を後に積むため）。
    /// この口だけが「⇧が今どうなったか」を正しく伝える。
    #[test]
    fn modifier_changes_are_delivered_with_the_new_value() {
        let mut state = AppState::new(RecordingApp::default());

        state.set_modifiers(Modifiers { shift: true, ..Default::default() });
        state.set_modifiers(Modifiers::default());

        let seen: Vec<bool> = state.app.modifier_changes.iter().map(|m| m.shift).collect();
        assert_eq!(seen, vec![true, false], "押下→解放が変化後の値で届くこと");
    }

    /// 配る前に runtime 自身の状態が更新されていること。順が逆だと、アプリが
    /// `on_input` の中で `ctx.shift_held` 相当を読んだ時に食い違う。
    #[test]
    fn the_runtime_state_is_updated_before_dispatch() {
        let mut state = AppState::new(RecordingApp::default());
        state.set_modifiers(Modifiers { alt: true, ..Default::default() });

        assert!(state.modifiers.alt, "runtime の状態も新しい値になっていること");
        assert_eq!(state.app.modifier_changes.len(), 1);
        assert!(state.app.modifier_changes[0].alt);
    }

    // -----------------------------------------------------------------
    // キー入力のルーティング
    // -----------------------------------------------------------------

    /// 本題の回帰: 解放が届かないと、アプリは「⇧を押している間」を持てない。
    /// 押下だけを配っていた頃は、押しっぱなしフラグが二度と落ちなかった。
    #[test]
    fn key_release_reaches_the_app() {
        let mut state = AppState::new(RecordingApp::default());

        state.modifiers = Modifiers { shift: true, ..Default::default() };
        state.handle_key_input(Key::Shift, true, Vec::new());
        state.modifiers = Modifiers::default();
        state.handle_key_input(Key::Shift, false, Vec::new());

        assert_eq!(
            state.app.keys,
            vec![(Key::Shift, true, true), (Key::Shift, false, false)],
            "押下と解放が両方、その時点の修飾キー付きで届くこと"
        );
    }

    /// 解放は「アプリへ転送する」だけ。副作用（選択解除・文字入力）まで走らせると、
    /// ⇧を離しただけで選択が消えるといった別のバグになる。
    #[test]
    fn key_release_has_no_side_effects() {
        let mut state = AppState::new(RecordingApp::default());
        state.selection = Some(TextSelection {
            anchor: (0, 0),
            head: (0, 3),
            anchor_content: "abc".into(),
            head_content: "abc".into(),
        });

        // 解放は選択を消さない。chars を渡しても文字入力にはならない
        // （実際の呼び出し側でも char_inputs は解放時に空を返す）。
        state.handle_key_input(Key::A, false, vec!['a']);
        assert!(state.selection.is_some(), "解放で選択が消えてはいけない");
        assert!(state.app.chars.is_empty(), "解放で文字が入ってはいけない");

        // 押下は従来どおり選択を解除し、文字を流す。
        state.handle_key_input(Key::A, true, vec!['a']);
        assert!(state.selection.is_none(), "押下は選択を解除する");
        assert_eq!(state.app.chars, vec!['a']);
    }

    /// 修飾キー単独押下は `Key::Other` に落ちることがあり、それは選択を消さない
    /// （⌘を押してから C、が選択を先に消してしまうため）。解放でも同じ。
    #[test]
    fn bare_modifier_does_not_clear_the_selection() {
        let mut state = AppState::new(RecordingApp::default());
        state.selection = Some(TextSelection {
            anchor: (0, 0),
            head: (0, 3),
            anchor_content: "abc".into(),
            head_content: "abc".into(),
        });

        state.handle_key_input(Key::Other, true, Vec::new());
        assert!(state.selection.is_some());
        state.handle_key_input(Key::Other, false, Vec::new());
        assert!(state.selection.is_some());
    }

    /// フォーカス可能な 2 要素を持つツリー。 Tab 移動の観測用。
    fn two_focusables() -> Element {
        sabitori_core::div().flex_col().children([
            sabitori_core::div()
                .id("a")
                .w(sabitori_core::Dimension::Px(100.0))
                .h(sabitori_core::Dimension::Px(30.0))
                .focusable(),
            sabitori_core::div()
                .id("b")
                .w(sabitori_core::Dimension::Px(100.0))
                .h(sabitori_core::Dimension::Px(30.0))
                .focusable(),
        ])
    }

    /// 前提: 消費しなければ Tab はフォーカスを動かす。 下のテストの対照。
    #[test]
    fn tab_moves_focus_when_the_app_does_not_consume_it() {
        let mut state = AppState::new(RecordingApp {
            tree: Some(Box::new(two_focusables)),
            ..Default::default()
        });
        run_frame(&mut state, 400.0, 300.0);

        state.handle_key_input(Key::Tab, true, Vec::new());
        assert!(state.focused_id.is_some(), "Tab でフォーカスが入る");
    }

    /// **issue #18 の回帰テスト.** `on_input` が `true` を返したら、 ランタイムの
    /// 既定動作 (Tab のフォーカス移動) を行わないこと。
    ///
    /// doc は "Return true if handled" と言っていたのに、 0.4.0 より前は戻り値を
    /// どの呼び出し箇所でも読んでいなかった。 Tab を補完に使うアプリのように、
    /// 既定動作を奪いたいケースが書けなかった。
    #[test]
    fn consuming_tab_prevents_the_runtime_from_moving_focus() {
        let mut state = AppState::new(RecordingApp {
            tree: Some(Box::new(two_focusables)),
            consume_all: true,
            ..Default::default()
        });
        run_frame(&mut state, 400.0, 300.0);

        state.handle_key_input(Key::Tab, true, Vec::new());

        assert_eq!(
            state.focused_id, None,
            "アプリが消費したのにランタイムがフォーカスを動かした"
        );
        // イベント自体は届いていること (消費 = 届かない、ではない)。
        assert!(
            state.app.keys.iter().any(|(k, pressed, _)| *k == Key::Tab && *pressed),
            "消費するアプリにもイベントは届く"
        );
    }

    /// **issue #18 の回帰テスト.** Escape のフォーカス解除も抑止できること。
    /// 自前のモーダルを Escape で閉じたいアプリ向け。
    #[test]
    fn consuming_escape_keeps_the_current_focus() {
        let mut state = AppState::new(RecordingApp {
            tree: Some(Box::new(two_focusables)),
            consume_all: true,
            ..Default::default()
        });
        run_frame(&mut state, 400.0, 300.0);
        state.focused_id = Some("a".to_string());

        state.handle_key_input(Key::Escape, true, Vec::new());

        assert_eq!(
            state.focused_id.as_deref(),
            Some("a"),
            "アプリが消費したのにフォーカスが外れた"
        );
    }

    /// **issue #15 の回帰テスト.** `view()` の中で実フォント計測が使えること。
    ///
    /// これが無いとキャレットの x 位置を計算する手段が無く、 等幅以外のテキスト欄に
    /// カーソルを置けない。 `ViewContext::mono_advance` (等幅 1 セルぶんの送り) が
    /// 唯一の計測手段だった頃は、 プロポーショナル書体では原理的に書けなかった。
    ///
    /// ランタイムが `measurer` を差し忘れると `None` へのフォールバック
    /// (mono_advance からの概算) に落ちるので、 **StubMeasure の値と一致するか**で
    /// 「概算ではなく本物が来ている」ことまで見る。
    #[test]
    fn view_can_measure_text_with_the_real_measurer() {
        let mut state = AppState::new(RecordingApp::default());
        run_frame(&mut state, 800.0, 600.0);

        // 配線そのもの。 値の比較では検出できない (下の注記参照)。
        assert!(
            state.app.measurer_present.get(),
            "ランタイムが ViewContext に計測器を差していない"
        );
        // 計測の中身。 StubMeasure は 1 文字 = font_size * 0.5 なので "ab" @ 20px = 20.0。
        //
        // 注意: この値だけでは配線漏れを検出できない。 StubMeasure から導かれる
        // `mono_advance` は 0.5 で、 計測器なしのフォールバック
        // (chars * mono_advance * font_size) と答えが一致するため。 上の
        // `measurer_present` が本命で、 こちらは計算そのものの確認。
        assert_eq!(state.app.measured_caret.get(), 20.0);
    }

    /// `input_delivery` の宣言が、 実際にランタイムを回したときの挙動と一致すること。
    ///
    /// 表は手書きなので、 放っておけば実装とズレる — それでは issue #12 の
    /// 「宣言はあるが配線が無い」 を別の形で再生産するだけになる。 ここでは
    /// **ヘッドレスで叩ける入口を持つ種別**について、 `ToApp` と宣言したものが
    /// 本当に `on_input` へ届くことを確認する。
    ///
    /// ポインタ系と IME は winit の `WindowEvent` からしか駆動できず、 それには
    /// 窓が要るのでここでは検証できない。 ヘッドレス駆動を公開 API にする
    /// issue #19 が入ったら、 残りもここに足すこと。
    #[test]
    fn declared_delivery_matches_reality() {
        use sabitori_input::Delivery;

        let mut state = AppState::new(RecordingApp::default());

        // 叩ける入口: キー入力 (文字つき)、修飾キーの変化、主ボタンの押下・解放、
        // ホイール。ポインタとホイールは winit を通さず runtime の入口を直接叩く
        // (Harness と同じ経路)。
        state.handle_key_input(Key::A, true, vec!['a']);
        state.set_modifiers(Modifiers { shift: true, ..Default::default() });
        state.press_primary();
        state.release_primary();
        state.wheel(0.0, -20.0, true, sabitori_input::WheelPhase::Moved);

        let driven = [
            InputEventKind::KeyInput,
            InputEventKind::CharInput,
            InputEventKind::ModifiersChanged,
            InputEventKind::PointerPressed,
            InputEventKind::PointerReleased,
            InputEventKind::Wheel,
        ];
        for kind in driven {
            assert_eq!(
                crate::declarative::input_delivery(kind),
                Delivery::ToApp,
                "{kind:?} を ToApp 以外に変えたなら、 このテストの driven からも外すこと"
            );
            assert!(
                state.app.received.contains(&kind),
                "{kind:?} は ToApp と宣言されているのに on_input へ届いていない"
            );
        }

        // 逆向きも見る: 宣言が ToApp でない種別が紛れ込んでいないこと。
        for kind in &state.app.received {
            assert_eq!(
                crate::declarative::input_delivery(*kind),
                Delivery::ToApp,
                "{kind:?} が on_input に届いているのに、 宣言が ToApp になっていない"
            );
        }
    }
}

/// Multiple [`HighlightSpec`]s on one text element.
///
/// One spec paints one color across its ranges (plus a second color for the
/// single `current` range), which covers find-in-page. Text carrying two
/// independent colorings at once — a new/old comparison with red deletions and
/// green insertions interleaved through one sentence — needs a spec per
/// coloring. See https://github.com/Mutafika/sabitori/issues/64.
#[cfg(test)]
mod highlight_tests {
    use super::*;
    use crate::bridge::TextHitLayout;
    use sabitori_core::{Color, HighlightSpec};
    use sabitori_text::GlyphHit;

    const DEL: Color = Color::new(0.9, 0.2, 0.2, 1.0);
    const ADD: Color = Color::new(0.2, 0.8, 0.3, 1.0);

    /// One glyph per byte on a single line, 10px wide each, so a byte range
    /// `(a, b)` lands at x = 10a with width 10(b - a).
    fn layout(len: usize, highlight: Vec<HighlightSpec>) -> TextHitLayout {
        TextHitLayout {
            text_idx: 0,
            content: std::sync::Arc::from("x".repeat(len).as_str()),
            hits: (0..len)
                .map(|i| GlyphHit {
                    byte_start: i,
                    byte_end: i + 1,
                    x: i as f32 * 10.0,
                    y: 0.0,
                    w: 10.0,
                    h: 16.0,
                    line_index: 0,
                })
                .collect(),
            clip_rect: None,
            highlight,
            link_ranges: None,
            no_select: false,
            owner: None,
        }
    }

    /// The regression: both colorings must survive. Before #64 the style field
    /// held a single spec, so the second `.highlight()` call replaced the first
    /// and one of the two colors vanished entirely.
    #[test]
    fn two_specs_both_paint() {
        let layouts = vec![layout(
            10,
            vec![
                HighlightSpec { ranges: vec![(0, 2)], color: DEL, ..Default::default() },
                HighlightSpec { ranges: vec![(5, 8)], color: ADD, ..Default::default() },
            ],
        )];
        let rects = crate::bridge::highlight_rects(&layouts);

        assert_eq!(rects.len(), 2, "one rect per range, both specs");
        assert_eq!(rects[0].fill_color, DEL.to_array());
        assert_eq!(rects[0].rect[0], 0.0);
        assert_eq!(rects[0].rect[2], 20.0, "bytes 0..2 = two 10px glyphs");
        assert_eq!(rects[1].fill_color, ADD.to_array());
        assert_eq!(rects[1].rect[0], 50.0);
        assert_eq!(rects[1].rect[2], 30.0);
    }

    /// Specs paint in call order, so the later one lands on top where they
    /// overlap. That is what lets an app put find-in-page over a diff coloring.
    #[test]
    fn later_specs_paint_over_earlier_ones() {
        let layouts = vec![layout(
            10,
            vec![
                HighlightSpec { ranges: vec![(0, 10)], color: DEL, ..Default::default() },
                HighlightSpec { ranges: vec![(2, 4)], color: ADD, ..Default::default() },
            ],
        )];
        let rects = crate::bridge::highlight_rects(&layouts);

        assert_eq!(rects.len(), 2);
        // Painter order is append order, so the narrow ADD rect is emitted last.
        assert_eq!(rects[0].fill_color, DEL.to_array());
        assert_eq!(rects[1].fill_color, ADD.to_array());
        assert_eq!(rects[1].rect[0], 20.0);
    }

    /// `current` still accents one range within its own spec, unchanged.
    #[test]
    fn current_still_overrides_within_a_spec() {
        let layouts = vec![layout(
            10,
            vec![HighlightSpec {
                ranges: vec![(0, 2), (4, 6)],
                color: DEL,
                current: Some(1),
                current_color: ADD,
            }],
        )];
        let rects = crate::bridge::highlight_rects(&layouts);

        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].fill_color, DEL.to_array());
        assert_eq!(rects[1].fill_color, ADD.to_array(), "the current range wins");
    }

    /// No specs, no rects — the default stays a no-op.
    #[test]
    fn no_specs_paints_nothing() {
        let rects = crate::bridge::highlight_rects(&[layout(10, Vec::new())]);
        assert!(rects.is_empty());
    }

    // ---------------------------------------------------------------
    // #68 — hit_test_text の距離足切り
    // ---------------------------------------------------------------

    /// `layout()` と同じ 1 行 10px グリッドを、 任意の index / 位置 / no_select で。
    /// 行は y = `y`..`y + 16`、 x = `x0`..`x0 + 10 * len`。
    fn hit_layout(idx: usize, len: usize, x0: f32, y: f32, no_select: bool) -> TextHitLayout {
        TextHitLayout {
            text_idx: idx,
            content: std::sync::Arc::from("x".repeat(len).as_str()),
            hits: (0..len)
                .map(|i| GlyphHit {
                    byte_start: i,
                    byte_end: i + 1,
                    x: x0 + i as f32 * 10.0,
                    y,
                    w: 10.0,
                    h: 16.0,
                    line_index: 0,
                })
                .collect(),
            clip_rect: None,
            highlight: Vec::new(),
            link_ranges: None,
            no_select,
            owner: None,
        }
    }

    /// 本題の回帰: 文字の無い場所を押しても、 遠くの label を掴んではいけない。
    /// 足切りが無かった頃はここで anchor が立ち、 そのままドラッグすると画面中の
    /// text が端から端まで選択されて青く染まった。
    #[test]
    fn strict_press_far_from_any_text_hits_nothing() {
        let layouts = vec![hit_layout(0, 10, 0.0, 0.0, false)]; // 0..100 × 0..16
        assert_eq!(
            AppState::<TestApp>::hit_test_text_in(&layouts, 600.0, 400.0, true),
            None,
            "キャンバスの真ん中を押しただけで selection が始まってはいけない"
        );
    }

    /// 一方 drag 中 (strict=false) は最近傍 snap のまま。 anchor が実テキスト上に
    /// 立っている以上、 余白へ払っても選択が伸び続けるのが期待値。
    #[test]
    fn lenient_drag_still_snaps_from_far_away() {
        let layouts = vec![hit_layout(0, 10, 0.0, 0.0, false)];
        assert_eq!(
            AppState::<TestApp>::hit_test_text_in(&layouts, 600.0, 400.0, false),
            Some((0, 10)),
            "最後の glyph の byte_end = 行末に snap"
        );
    }

    /// 文字の上はもちろん当たる。 2 文字目 (x = 10..20) の左半分 → byte_start = 1。
    #[test]
    fn strict_press_on_a_glyph_hits_it() {
        let layouts = vec![hit_layout(0, 10, 0.0, 0.0, false)];
        assert_eq!(
            AppState::<TestApp>::hit_test_text_in(&layouts, 12.0, 8.0, true),
            Some((0, 1))
        );
    }

    /// 行末の少し先を押したら行末 caret に snap する (許容 = 行高 1 つぶん)。
    /// ここまで切ってしまうと「行の後ろをクリックして行末に caret」が死ぬ。
    #[test]
    fn strict_press_just_past_the_line_end_snaps_to_it() {
        let layouts = vec![hit_layout(0, 10, 0.0, 0.0, false)];
        assert_eq!(
            AppState::<TestApp>::hit_test_text_in(&layouts, 110.0, 8.0, true),
            Some((0, 10)),
            "行末 +10px は許容 (16px) の内側"
        );
        assert_eq!(
            AppState::<TestApp>::hit_test_text_in(&layouts, 130.0, 8.0, true),
            None,
            "行末 +30px は許容の外 = 当たっていない"
        );
    }

    /// 縦は行高の半分まで。 行間の中点を越えたら当たっていない。
    #[test]
    fn strict_press_below_the_line_misses() {
        let layouts = vec![hit_layout(0, 10, 0.0, 0.0, false)];
        assert_eq!(
            AppState::<TestApp>::hit_test_text_in(&layouts, 50.0, 20.0, true),
            Some((0, 5)),
            "行の下 4px は許容 (8px) の内側"
        );
        assert_eq!(
            AppState::<TestApp>::hit_test_text_in(&layouts, 50.0, 40.0, true),
            None,
            "行の下 24px は許容の外"
        );
    }

    // ---------------------------------------------------------------
    // #67 — no_select
    // ---------------------------------------------------------------

    /// `.no_select()` した text は、 その文字の**真上**を押しても anchor にならない。
    #[test]
    fn no_select_text_is_never_hit() {
        let layouts = vec![hit_layout(0, 10, 0.0, 0.0, true)];
        assert_eq!(AppState::<TestApp>::hit_test_text_in(&layouts, 12.0, 8.0, true), None);
        assert_eq!(AppState::<TestApp>::hit_test_text_in(&layouts, 12.0, 8.0, false), None);
    }

    /// no_select は anchor/head にならないだけでは足りない。 選択範囲に挟まれた時に
    /// 塗られてしまうと「選択できないはずの label が選択済みに見える」。
    #[test]
    fn no_select_text_caught_in_a_range_is_not_painted() {
        let layouts = vec![
            hit_layout(0, 4, 0.0, 0.0, false),
            hit_layout(1, 4, 0.0, 20.0, true), // 挟まれる chrome
            hit_layout(2, 4, 0.0, 40.0, false),
        ];
        let sel = TextSelection {
            anchor: (0, 0),
            head: (2, 4),
            anchor_content: "xxxx".into(),
            head_content: "xxxx".into(),
        };
        let rects = AppState::<TestApp>::compute_selection_rects(Some(&sel), &layouts, DEL);

        assert_eq!(rects.len(), 2, "no_select の 1 行を飛ばして 2 行ぶんだけ塗る");
        assert_eq!(rects[0].rect[1], 0.0);
        assert_eq!(rects[1].rect[1], 40.0, "y=20 の no_select 行は塗られない");
    }

    // ---------------------------------------------------------------
    // #107 — 選択範囲をアプリが読む
    // ---------------------------------------------------------------

    /// 1 字 = 3 バイト (漢字) を 10px ずつ並べた 1 行。
    fn owned(idx: usize, owner: Option<&str>, content: &str, y: f32) -> TextHitLayout {
        TextHitLayout {
            owner: owner.map(std::sync::Arc::from),
            content: std::sync::Arc::from(content),
            hits: content
                .char_indices()
                .enumerate()
                .map(|(i, (b, c))| GlyphHit {
                    byte_start: b,
                    byte_end: b + c.len_utf8(),
                    x: i as f32 * 10.0,
                    y,
                    w: 10.0,
                    h: 16.0,
                    line_index: 0,
                })
                .collect(),
            ..hit_layout(idx, 0, 0.0, y, false)
        }
    }

    fn select(anchor: (usize, usize), head: (usize, usize), a: &str, h: &str) -> TextSelection {
        TextSelection { anchor, head, anchor_content: a.into(), head_content: h.into() }
    }

    /// 段落をまたいだ選択は、段落ごとに id・全文・バイト範囲・画面上の矩形で渡る。
    /// ⌘C の文字列と同じ所から作る。
    #[test]
    fn a_selection_is_given_as_owner_content_and_byte_range() {
        let p1 = "故意又は過失";
        let p2 = "他人の権利";
        let layouts = vec![
            owned(0, Some("art@第709条"), p1, 0.0),
            owned(1, None, "見出し", 20.0),
            owned(2, Some("art@第710条"), p2, 40.0),
        ];
        // 「過失」(6..) から 2 つ先の段落の「他人」(..6) まで。後ろから前へ選んでも同じ。
        let sel = select((2, 6), (0, 12), p2, p1);
        let got = AppState::<TestApp>::selection_snapshot_of(Some(&sel), &layouts).unwrap();

        assert_eq!(got.pieces.len(), 3);
        let first = &got.pieces[0];
        assert_eq!(first.owner.as_deref(), Some("art@第709条"));
        assert_eq!(&*first.content, p1);
        assert_eq!(first.range, 12..18);
        assert_eq!(first.text(), "過失");
        assert_eq!(first.rect, sabitori_core::Rect::new(40.0, 0.0, 20.0, 16.0));
        assert_eq!(got.pieces[1].owner, None);
        assert_eq!(got.pieces[2].range, 0..6);
        assert_eq!(got.pieces[2].text(), "他人");
        assert_eq!(got.text, "過失\n見出し\n他人");
        assert_eq!(got.bounds(), Some(sabitori_core::Rect::new(0.0, 0.0, 60.0, 56.0)));
    }

    /// 同じ行の別の要素の間は、離れていればタブ、字 1 つぶんなら空白、
    /// 詰まっていれば何も入れない (#111)。
    #[test]
    fn pieces_on_one_row_are_joined_by_tab_space_or_nothing() {
        let at = |idx: usize, content: &str, x0: f32| TextHitLayout {
            text_idx: idx,
            ..{
                let mut l = owned(idx, None, content, 0.0);
                for h in &mut l.hits {
                    h.x += x0;
                }
                l
            }
        };
        // 「会員番号」(4 字 = 0..40) … 離れて 「C001」(200..)
        let layouts = vec![at(0, "会員番号", 0.0), at(1, "C001", 200.0)];
        let sel = select((0, 0), (1, 4), "会員番号", "C001");
        let got = AppState::<TestApp>::selection_snapshot_of(Some(&sel), &layouts).unwrap();
        assert_eq!(got.text, "会員番号\tC001");
        // 字 1 つぶん空いた語の間は空白、詰まった 1 字ずつの要素はそのまま。
        let layouts = vec![at(0, "ab", 0.0), at(1, "cd", 30.0), at(2, "e", 50.0)];
        let sel = select((0, 0), (2, 1), "ab", "e");
        let got = AppState::<TestApp>::selection_snapshot_of(Some(&sel), &layouts).unwrap();
        assert_eq!(got.text, "ab cde");
    }

    #[test]
    fn an_empty_selection_is_none() {
        let layouts = vec![owned(0, Some("p"), "abc", 0.0)];
        let sel = select((0, 1), (0, 1), "abc", "abc");
        assert_eq!(AppState::<TestApp>::selection_snapshot_of(Some(&sel), &layouts), None);
    }

    #[derive(Default)]
    struct Marker {
        seen: Vec<Option<String>>,
        clear: bool,
    }
    impl DeclarativeApp for Marker {
        fn view(&self, _ctx: &ViewContext) -> Element {
            sabitori_core::div()
        }
        fn on_selection_changed(&mut self, sel: Option<&sabitori_core::SelectedText>) {
            self.seen.push(sel.map(|s| s.text.clone()));
        }
        fn take_clear_text_selection(&mut self) -> bool {
            std::mem::take(&mut self.clear)
        }
    }

    /// 変わったときだけ知らせる (描くたびには知らせない)。アプリが頼めば消える。
    #[test]
    fn the_app_hears_each_change_once_and_can_clear_it() {
        let layouts = vec![owned(0, Some("p"), "abcdef", 0.0)];
        let mut app = Marker::default();
        let mut snapshot = None;
        let mut selecting = false;
        let mut sel = Some(select((0, 0), (0, 2), "abcdef", "abcdef"));
        let sync = |app: &mut Marker, sel: &mut Option<TextSelection>, selecting: &mut bool, snap: &mut Option<_>| {
            AppState::<Marker>::sync_selection(app, sel, selecting, &layouts, snap)
        };
        let mut probe = Some(select((0, 0), (0, 1), "abcdef", "abcdef"));
        let mut probe_snap = None;
        let mut probe_app = Marker::default();
        assert!(sync(&mut probe_app, &mut probe, &mut selecting, &mut probe_snap), "変わった = もう 1 枚");
        assert!(!sync(&mut probe_app, &mut probe, &mut selecting, &mut probe_snap), "同じなら描き足さない");

        sync(&mut app, &mut sel, &mut selecting, &mut snapshot);
        sync(&mut app, &mut sel, &mut selecting, &mut snapshot);
        assert_eq!(app.seen, [Some("ab".to_string())], "同じ範囲で 2 度知らせた");

        sel.as_mut().unwrap().head = (0, 4);
        sync(&mut app, &mut sel, &mut selecting, &mut snapshot);
        assert_eq!(app.seen.last(), Some(&Some("abcd".to_string())));

        // マーカーを付けたので消してほしい。
        app.clear = true;
        sync(&mut app, &mut sel, &mut selecting, &mut snapshot);
        assert!(sel.is_none());
        assert_eq!(app.seen.last(), Some(&None));
        assert_eq!(snapshot, None, "ctx.text_selection() も空になる");
        assert_eq!(app.seen.len(), 3);
    }

    // ---------------------------------------------------------------
    // #108 — タッチで文字を選ぶ
    // ---------------------------------------------------------------

    use winit::event::TouchPhase;

    const LAW: &str = "損害賠償の責任を負う";

    /// 1 行目 = LAW (1 字 10px・y 0..16)、2 行目 = "abcdef" (y 40..56)。
    fn touch_state() -> AppState<TestApp> {
        let mut state = AppState::new(TestApp);
        state.text_layouts = vec![owned(0, Some("p1"), LAW, 0.0), owned(1, Some("p2"), "abcdef", 40.0)];
        state
    }

    fn held<A: DeclarativeApp>(state: &mut AppState<A>, secs: f32) {
        let mut t = 0.0;
        while t < secs {
            state.advance(0.1);
            t += 0.1;
        }
    }

    fn range(state: &AppState<TestApp>) -> Option<((usize, usize), (usize, usize))> {
        state.selection.as_ref().map(|s| s.range_normalized())
    }

    /// 長押しで、指の下の語 (漢字の続き) を選ぶ。離してもタップにならず、選択は残る。
    #[test]
    fn a_long_press_selects_the_word_under_the_finger() {
        let mut state = touch_state();
        state.handle_touch(TouchPhase::Started, 1, 25.0, 8.0); // 「賠」
        held(&mut state, 0.3);
        assert!(state.selection.is_none(), "0.3 秒ではまだ");
        held(&mut state, 0.3);
        assert_eq!(range(&state), Some(((0, 0), (0, "損害賠償".len()))));
        assert!(state.selection_handles, "指で選んだらつまみを出す");
        state.handle_touch(TouchPhase::Ended, 1, 25.0, 8.0);
        assert!(state.selection.is_some(), "離しても残る");
    }

    /// 動かした指はスクロール。長押しにならない。
    #[test]
    fn a_finger_that_moves_scrolls_instead() {
        let mut state = touch_state();
        state.handle_touch(TouchPhase::Started, 1, 25.0, 8.0);
        state.handle_touch(TouchPhase::Moved, 1, 25.0, 30.0);
        held(&mut state, 1.0);
        assert!(state.selection.is_none());
    }

    #[test]
    fn a_long_press_on_nothing_selects_nothing() {
        let mut state = touch_state();
        state.handle_touch(TouchPhase::Started, 1, 300.0, 200.0);
        held(&mut state, 1.0);
        assert!(state.selection.is_none());
        assert!(!state.long_press_pending(), "1 回数えたら待たない");
    }

    /// 長押しのまま指を動かすと伸びる。つかんだ語は含んだまま。
    #[test]
    fn dragging_after_the_long_press_extends_the_selection() {
        let mut state = touch_state();
        state.handle_touch(TouchPhase::Started, 1, 65.0, 8.0); // 「責」
        held(&mut state, 0.6);
        assert_eq!(range(&state), Some(((0, "損害賠償の".len()), (0, "損害賠償の責任".len()))));
        state.handle_touch(TouchPhase::Moved, 1, 38.0, 48.0); // 2 行目の "abcd|"
        assert_eq!(range(&state), Some(((0, "損害賠償の".len()), (1, 4))));
        state.handle_touch(TouchPhase::Moved, 1, 12.0, 8.0); // 前へ
        assert_eq!(range(&state), Some(((0, 3), (0, "損害賠償の責任".len()))), "語の終わりを残して前へ");
    }

    /// 選択の外をタップすると消える。つまみをつかむと端を動かせる。
    #[test]
    fn a_tap_clears_and_the_handles_move_the_ends() {
        let mut state = touch_state();
        state.handle_touch(TouchPhase::Started, 1, 25.0, 8.0);
        held(&mut state, 0.6);
        state.handle_touch(TouchPhase::Ended, 1, 25.0, 8.0);

        // 終わりのつまみ (「償」の右下・丸の中心は x 40, y 22) を 2 行目へ。
        state.handle_touch(TouchPhase::Started, 2, 41.0, 24.0);
        state.handle_touch(TouchPhase::Moved, 2, 21.0, 64.0);
        state.handle_touch(TouchPhase::Ended, 2, 21.0, 64.0);
        assert_eq!(range(&state), Some(((0, 0), (1, 2))), "終わりが 2 行目の ab| へ");
        assert!(state.selection.is_some(), "つまみを離してもタップにならない");

        // 始まりのつまみ (x 0, y -6) を右へ。
        state.handle_touch(TouchPhase::Started, 3, 1.0, -5.0);
        state.handle_touch(TouchPhase::Moved, 3, 29.0, -5.0);
        state.handle_touch(TouchPhase::Ended, 3, 29.0, -5.0);
        assert_eq!(range(&state), Some(((0, "損害賠".len()), (1, 2))), "x 29 に近い字の間 (賠|償)");

        // 選択の外をタップ。
        state.handle_touch(TouchPhase::Started, 4, 300.0, 200.0);
        state.handle_touch(TouchPhase::Ended, 4, 300.0, 200.0);
        assert!(state.selection.is_none());
        assert!(!state.selection_handles);
    }

    /// 当たり領域だけを置く (文字は `touch_state` の合成の配置)。
    fn with_regions(state: &mut AppState<TestApp>, root: Element) {
        state.last_build = Some(sabitori_core::build::build_tree(&root, 400.0, 300.0));
    }

    /// 選択のすぐ下に置いたアプリのメニューは、つまみの届く範囲に重なっても押せる。
    /// アプリが実際に書く 2 通り (`.click` と、id を `on_click` で受ける `button()`) で確かめる。
    #[test]
    fn a_menu_button_next_to_a_handle_is_still_a_button() {
        use sabitori_core::element::{button, div, Px};
        struct Page(fn(&ViewContext) -> Element);
        impl DeclarativeApp for Page {
            fn view(&self, ctx: &ViewContext) -> Element {
                // 終わりのつまみ (40, 22) の真下 12px。
                let under = (self.0)(ctx).absolute().pos(20.0, 28.0).w(Px(60.0)).h(Px(20.0));
                div().w(Px(400.0)).h(Px(300.0)).child(under)
            }
        }
        let select_then_show = |under| {
            let mut state = AppState::new(Page(under));
            state.text_layouts = touch_state().text_layouts;
            state.handle_touch(TouchPhase::Started, 1, 25.0, 8.0);
            held(&mut state, 0.6);
            state.handle_touch(TouchPhase::Ended, 1, 25.0, 8.0);
            let frame = state.build_frame(400.0, 300.0, &crate::testing::StubMeasure);
            state.commit_build(frame.build_result);
            state
        };
        for (how, under) in [
            (".click", (|ctx| div().click(ctx, "mark", |_: &mut Page| {})) as fn(&ViewContext) -> Element),
            ("button()", |_| button("マーカー").id("mark")),
        ] {
            let state = select_then_show(under);
            assert!(state.grab_selection_handle(41.0, 34.0).is_none(), "{how}: ボタンの上はつまみにならない");
            assert!(state.grab_selection_handle(41.0, 22.0).is_some(), "{how}: ボタンの外の丸はつかめる");
        }
        // 押しても何もしない物の上なら、つまみが先。
        assert!(select_then_show(|_| div().id("note")).grab_selection_handle(41.0, 34.0).is_some());
    }

    /// 指を離したら「上にある」は残らない。ホバーで出る物が見えないまま押せないように。
    #[test]
    fn lifting_the_finger_leaves_nothing_hovered() {
        use sabitori_core::element::{div, Px};
        let mut state = touch_state();
        with_regions(&mut state, div().w(Px(400.0)).h(Px(300.0)).child(div().id("tab").w(Px(100.0)).h(Px(30.0))));
        state.handle_touch(TouchPhase::Started, 1, 20.0, 10.0);
        state.handle_touch(TouchPhase::Moved, 1, 21.0, 10.0);
        assert_eq!(state.hovered_id.as_deref(), Some("tab"), "触れている間は上にある");
        state.handle_touch(TouchPhase::Ended, 1, 21.0, 10.0);
        assert_eq!(state.hovered_id, None);
    }

    /// スクロールする欄の中のつかめる行は、なぞればスクロール、長押しでつかむ。
    #[test]
    fn a_draggable_row_in_a_scroller_is_grabbed_only_by_a_long_press() {
        use sabitori_core::element::{div, Px};
        let list = || {
            div().w(Px(400.0)).h(Px(300.0)).child(
                div().id("list").scroll("list").w(Px(400.0)).h(Px(300.0)).child(
                    div().id("row").draggable("row-1").w(Px(400.0)).h(Px(40.0)),
                ),
            )
        };
        // なぞると、つかまずにスクロールする。
        let mut state = touch_state();
        state.scroll_states.insert("list".into(), sabitori_widgets::ScrollView::new(300.0, 1000.0));
        with_regions(&mut state, list());
        state.handle_touch(TouchPhase::Started, 1, 20.0, 20.0);
        state.handle_touch(TouchPhase::Moved, 1, 20.0, 60.0);
        held(&mut state, 0.6);
        assert!(!state.drag_manager.is_active(), "長押しの前に動いた指はスクロール");
        state.handle_touch(TouchPhase::Ended, 1, 20.0, 60.0);
        // 長押しすると、動かす前につかむ。
        let mut state = touch_state();
        state.scroll_states.insert("list".into(), sabitori_widgets::ScrollView::new(300.0, 1000.0));
        with_regions(&mut state, list());
        state.handle_touch(TouchPhase::Started, 1, 20.0, 20.0);
        assert!(!state.drag_manager.is_active(), "押しただけではつかまない");
        held(&mut state, 0.6);
        assert!(state.drag_manager.is_active(), "長押しでつかむ");
        assert!(state.selection.is_none());
    }

    /// つかんで動かせる要素の上の長押しはドラッグのため。文字を選ばない。
    #[test]
    fn a_long_press_on_a_draggable_card_does_not_select() {
        use sabitori_core::element::{div, Px};
        let mut state = touch_state();
        with_regions(
            &mut state,
            div().w(Px(400.0)).h(Px(300.0)).child(div().id("card").draggable("card-1").w(Px(200.0)).h(Px(20.0))),
        );
        state.handle_touch(TouchPhase::Started, 1, 25.0, 8.0);
        held(&mut state, 0.6);
        assert!(state.selection.is_none());
    }

    // ---------------------------------------------------------------
    // 長押しして動かさずに離す (`on_long_press`。iPad の長押しのメニュー)
    // ---------------------------------------------------------------

    #[derive(Default)]
    struct Menus {
        /// `on_long_press` が受けるか (返す値)。
        takes_long_press: bool,
        clicked: Vec<String>,
        long_pressed: Vec<String>,
        dropped: Vec<(String, String)>,
    }
    impl DeclarativeApp for Menus {
        fn view(&self, _ctx: &ViewContext) -> Element {
            sabitori_core::div()
        }
        fn on_click(&mut self, id: &str) {
            self.clicked.push(id.to_string());
        }
        fn on_long_press(&mut self, id: &str, _x: f32, _y: f32) -> bool {
            self.long_pressed.push(id.to_string());
            self.takes_long_press
        }
        fn on_drop(&mut self, data: &str, target_id: &str) {
            self.dropped.push((data.to_string(), target_id.to_string()));
        }
    }

    /// スクロールする一覧 (y 0..300) に、押せてつかめる行 (y 0..40) と、落とし先 (y 200..240)。
    /// 長押しを受ける (メニューを開く) アプリ。
    fn menus() -> AppState<Menus> {
        use sabitori_core::element::{div, Px};
        let mut state = AppState::new(Menus { takes_long_press: true, ..Menus::default() });
        state.scroll_states.insert("list".into(), sabitori_widgets::ScrollView::new(300.0, 1000.0));
        state.last_build = Some(sabitori_core::build::build_tree(
            &div().w(Px(400.0)).h(Px(300.0)).child(
                div().id("list").scroll("list").w(Px(400.0)).h(Px(300.0)).children([
                    div().id("row").draggable("row-1").w(Px(400.0)).h(Px(40.0)),
                    div().id("bin").droppable().absolute().pos(0.0, 200.0).w(Px(400.0)).h(Px(40.0)),
                ]),
            ),
            400.0,
            300.0,
        ));
        state
    }

    fn hold<A: DeclarativeApp>(state: &mut AppState<A>, secs: f32) {
        let mut t = 0.0;
        while t < secs {
            state.advance(0.1);
            t += 0.1;
        }
    }

    /// 長押しで行が浮き (つかむ)、動かさずに離すとアプリに聞く。受けたらタップにも
    /// ドロップにもならず、つかんだ物は放す。
    #[test]
    fn a_long_press_released_in_place_goes_to_the_app() {
        let mut state = menus();
        state.handle_touch(TouchPhase::Started, 1, 20.0, 20.0);
        hold(&mut state, 0.6);
        assert!(state.drag_manager.is_active(), "長押しで浮く");
        state.handle_touch(TouchPhase::Ended, 1, 20.0, 20.0);
        assert_eq!(state.app.long_pressed, ["row"]);
        assert!(state.app.clicked.is_empty(), "タップではない");
        assert!(state.app.dropped.is_empty());
        assert!(!state.drag_manager.is_active(), "放した");
    }

    /// 長押しして離さずに動かせば、これまでどおりドラッグ。`on_long_press` は鳴らない。
    #[test]
    fn a_long_press_then_a_move_drags() {
        let mut state = menus();
        state.handle_touch(TouchPhase::Started, 1, 20.0, 20.0);
        hold(&mut state, 0.6);
        state.handle_touch(TouchPhase::Moved, 1, 20.0, 120.0);
        state.handle_touch(TouchPhase::Moved, 1, 20.0, 220.0);
        state.handle_touch(TouchPhase::Ended, 1, 20.0, 220.0);
        assert_eq!(state.app.dropped, [("row-1".to_string(), "bin".to_string())]);
        assert!(state.app.long_pressed.is_empty());
        assert!(state.app.clicked.is_empty());
    }

    /// ボタン 1 つ (x 0..100, y 0..30) だけの画面。
    fn button(takes_long_press: bool) -> AppState<Menus> {
        use sabitori_core::element::{div, Px};
        let mut state = AppState::new(Menus { takes_long_press, ..Menus::default() });
        state.last_build = Some(sabitori_core::build::build_tree(
            &div().w(Px(400.0)).h(Px(300.0)).child(div().id("btn").w(Px(100.0)).h(Px(30.0))),
            400.0,
            300.0,
        ));
        state
    }

    /// 長押しを受けないアプリ (既定) では、ゆっくり押して離したボタンもクリック
    /// (v0.63.0 までと同じ)。つかめる行は長押しで浮き、動かさずに離せば今までどおり
    /// 離した所に落とす (ここは落とし先が無いので何も起きない)。
    #[test]
    fn a_long_press_the_app_does_not_take_is_still_a_click() {
        let mut state = button(false);
        state.handle_touch(TouchPhase::Started, 1, 20.0, 10.0);
        hold(&mut state, 0.6);
        state.handle_touch(TouchPhase::Ended, 1, 20.0, 10.0);
        assert_eq!(state.app.long_pressed, ["btn"], "聞きはする");
        assert_eq!(state.app.clicked, ["btn"]);

        let mut state = menus();
        state.app.takes_long_press = false;
        state.handle_touch(TouchPhase::Started, 1, 20.0, 20.0);
        hold(&mut state, 0.6);
        assert!(state.drag_manager.is_active(), "長押しで浮く");
        state.handle_touch(TouchPhase::Ended, 1, 20.0, 20.0);
        assert!(state.app.clicked.is_empty(), "つかんだ物はクリックにしない (今までどおり)");
        assert!(state.app.dropped.is_empty());
        assert!(!state.drag_manager.is_active());
    }

    /// 長押しを受けるアプリでは、長押しして離したボタンはクリックせず `on_long_press`
    /// だけ鳴る。短いタップはクリックのまま。
    #[test]
    fn a_long_press_the_app_takes_is_not_a_click() {
        let mut state = button(true);
        state.handle_touch(TouchPhase::Started, 1, 20.0, 10.0);
        state.handle_touch(TouchPhase::Ended, 1, 20.0, 10.0);
        assert_eq!(state.app.clicked, ["btn"]);
        assert!(state.app.long_pressed.is_empty(), "短いタップでは鳴らない");
        state.handle_touch(TouchPhase::Started, 2, 20.0, 10.0);
        hold(&mut state, 0.6);
        state.handle_touch(TouchPhase::Ended, 2, 20.0, 10.0);
        assert_eq!(state.app.long_pressed, ["btn"]);
        assert_eq!(state.app.clicked, ["btn"], "長押しはクリックしない");
    }

    // ---------------------------------------------------------------
    // #111 — 押せる要素の中の文字は、離すまでクリックを待つ
    // ---------------------------------------------------------------

    #[derive(Default)]
    struct Rows {
        clicked: Vec<String>,
    }
    impl DeclarativeApp for Rows {
        fn view(&self, _ctx: &ViewContext) -> Element {
            sabitori_core::div()
        }
        fn on_click(&mut self, id: &str) {
            self.clicked.push(id.to_string());
        }
    }

    /// 本文中のリンク (「第1条」の 3 字、x 0..30) をタップすると、マウスで押したときと
    /// 同じくその id が鳴る。前は指の道がリンクを見ておらず、何も起きなかった。
    #[test]
    fn tapping_a_link_in_body_text_fires_it() {
        let link = |state: &mut AppState<Rows>| {
            let mut layout = owned(0, None, "第1条を見よ", 0.0);
            layout.link_ranges = Some(vec![sabitori_core::LinkRange {
                start: 0,
                end: "第1条".len(),
                id: "art-1".into(),
                tooltip: None,
                color: sabitori_core::Color::WHITE,
            }]);
            state.text_layouts = vec![layout];
        };
        let mut state = AppState::new(Rows::default());
        link(&mut state);
        state.handle_touch(TouchPhase::Started, 1, 15.0, 8.0);
        state.handle_touch(TouchPhase::Ended, 1, 15.0, 8.0);
        assert_eq!(state.app.clicked, ["art-1"]);

        // リンクの外 (「見よ」) をタップしても鳴らない。
        state.handle_touch(TouchPhase::Started, 1, 45.0, 8.0);
        state.handle_touch(TouchPhase::Ended, 1, 45.0, 8.0);
        assert_eq!(state.app.clicked, ["art-1"]);
    }

    /// 一覧の行 (id 付き・押すと詳細へ) の上に、1 行目の文字 (x 0..60, y 0..16)。
    fn rows() -> AppState<Rows> {
        use sabitori_core::element::{div, Px};
        let mut state = AppState::new(Rows::default());
        state.text_layouts = vec![owned(0, Some("row-1"), "C00001", 0.0)];
        state.last_build = Some(sabitori_core::build::build_tree(
            &div().w(Px(400.0)).h(Px(300.0)).child(div().id("row-1").w(Px(300.0)).h(Px(24.0))),
            400.0,
            300.0,
        ));
        state
    }

    fn press(state: &mut AppState<Rows>, x: f32, y: f32) {
        state.pointer_moved_to(x, y);
        state.press_primary();
    }

    #[test]
    fn a_click_on_row_text_fires_on_release_when_the_pointer_did_not_move() {
        let mut state = rows();
        press(&mut state, 25.0, 8.0);
        assert!(state.app.clicked.is_empty(), "押した瞬間には鳴らさない");
        state.release_primary();
        assert_eq!(state.app.clicked, ["row-1"]);
        assert!(state.selection.is_none());
    }

    #[test]
    fn dragging_across_row_text_selects_it_instead_of_clicking() {
        let mut state = rows();
        press(&mut state, 2.0, 8.0);
        state.pointer_moved_to(42.0, 8.0);
        state.release_primary();
        assert!(state.app.clicked.is_empty(), "選んだのに詳細へ移った");
        assert_eq!(state.selected_text().as_deref(), Some("C000"));
    }

    /// 手のぶれ (数 px・字の真ん中をまたいで 1 字選ばれる) はクリック。
    #[test]
    fn a_wobble_on_row_text_is_still_a_click() {
        let mut state = rows();
        press(&mut state, 14.0, 8.0);
        state.pointer_moved_to(16.0, 9.0); // 2 字目の真ん中 (15) をまたぐ
        state.release_primary();
        assert_eq!(state.app.clicked, ["row-1"]);
        assert!(state.selection.is_none(), "ぶれで選ばれた字は残さない");
    }

    /// 選べない文字 (`.no_select()` — メニュー・選択肢・窓の見出し) は、押した瞬間に鳴る。
    #[test]
    fn no_select_text_keeps_press_timing() {
        let mut state = rows();
        state.text_layouts[0].no_select = true;
        press(&mut state, 25.0, 8.0);
        assert_eq!(state.app.clicked, ["row-1"]);
    }

    /// 文字の無い所 (行の余白) は今までどおり押した瞬間に鳴る。
    #[test]
    fn a_click_on_row_padding_still_fires_on_press() {
        let mut state = rows();
        press(&mut state, 250.0, 8.0);
        assert_eq!(state.app.clicked, ["row-1"]);
        state.release_primary();
        assert_eq!(state.app.clicked, ["row-1"], "離して 2 度目は鳴らない");
    }

    struct TestApp;
    impl DeclarativeApp for TestApp {
        fn view(&self, _ctx: &ViewContext) -> Element {
            sabitori_core::div()
        }
    }
}

/// クリップボード (⌘C / ⌘X / ⌘V) を**ランタイム経由で**通す。
///
/// unit test に置いてあるのは、 `clipboard::write_text` / `read_text` が
/// `cfg(test)` のときだけスレッドローカルの偽クリップボードを見るため
/// (`tests/` の integration test からは実物が見える)。 実クリップボードを叩くと、
/// `cargo test` で開発者の手元の内容が消え、 ヘッドレスな CI では結果が環境依存に
/// なる。
#[cfg(test)]
mod clipboard_tests {
    use super::*;
    use crate::testing::Harness;
    use sabitori_core::Px;
    use sabitori_widgets::{text_input, TextInputState, TextInputStyle};

    struct Form {
        name: TextInputState,
    }

    impl Form {
        fn new() -> Self {
            Self { name: TextInputState::new("名前") }
        }

        fn style() -> TextInputStyle {
            TextInputStyle {
                bg: sabitori_core::Color::from_hex("#202020"),
                border: sabitori_core::Color::from_hex("#404040"),
                text: sabitori_core::Color::WHITE,
                placeholder: sabitori_core::Color::from_hex("#808080"),
                font_size: 14.0,
                radius: 4.0,
                padding: 8.0,
                focus_border: None,
                caret: None,
                preedit: None,
                selection: None,
            }
        }
    }

    impl DeclarativeApp for Form {
        fn view(&self, ctx: &ViewContext) -> Element {
            sabitori_core::div()
                .flex_col()
                .w_full()
                .h_full()
                .children([
                    text_input(ctx, "name", &self.name, &Self::style()),
                    sabitori_core::div().id("elsewhere").w_full().h(Px(40.0)),
                ])
        }
    }

    fn primary() -> Modifiers {
        if cfg!(target_os = "macos") {
            Modifiers { meta: true, ..Default::default() }
        } else {
            Modifiers { ctrl: true, ..Default::default() }
        }
    }

    /// 欄にフォーカスを置いて "abcd" を全選択した状態を作る。
    fn selected_field() -> Harness<Form> {
        crate::clipboard::test_clear();
        let mut h = Harness::new(Form::new(), 400.0, 200.0);
        h.frame();
        h.click("name");
        h.text("abcd");
        h.key(Key::A, primary()); // Select all.
        h
    }

    /// **issue #33 の本体。** ⌘C が実際にクリップボードへ書くこと。
    ///
    /// 以前は欄が `Key::C` を消費して `true` を返し、 ランタイムのコピーが
    /// `!handled` の内側で止まっていたので、 **何も起きなかった**。
    #[test]
    fn copy_writes_the_field_selection() {
        let mut h = selected_field();

        h.key(Key::C, primary());

        assert_eq!(crate::clipboard::read_text().as_deref(), Some("abcd"));
        assert_eq!(h.app().name.text(), "abcd", "コピーは本文を変えない");
    }

    /// **issue #33 の本体。** ⌘X が「消す」だけでなく「残す」こと。
    ///
    /// 以前は欄が自分で `delete_selection()` してから `true` を返していたので、
    /// 選択は消えるのにクリップボードには何も入らず、 切り取った文字列が
    /// どこにも残らなかった。
    #[test]
    fn cut_removes_the_selection_and_keeps_it() {
        let mut h = selected_field();

        h.key(Key::X, primary());

        assert_eq!(h.app().name.text(), "", "切り取ったので本文からは消える");
        assert_eq!(crate::clipboard::read_text().as_deref(), Some("abcd"));
    }

    /// 切り取ったものが**戻せる**こと。 C・X・V が 1 本の経路に乗っている
    /// ことの確認でもある。
    #[test]
    fn cut_then_paste_restores_the_text() {
        let mut h = selected_field();

        h.key(Key::X, primary());
        h.key(Key::V, primary());

        assert_eq!(h.app().name.text(), "abcd");
    }

    /// **書けなかったら消さない。** 順序が逆だと、 クリップボードに書けない環境
    /// (wasm、 arboard がハンドルを開けない環境) で「消えたのにどこにも残らない」
    /// が復活する — issue #33 で報告された症状そのもの。
    #[test]
    fn cut_keeps_the_text_when_the_clipboard_write_fails() {
        let mut h = selected_field();
        crate::clipboard::test_set_writable(false);

        h.key(Key::X, primary());

        assert_eq!(h.app().name.text(), "abcd", "書けなかったのだから消さない");
        crate::clipboard::test_set_writable(true);
    }

    // -----------------------------------------------------------------
    // 伏字の欄 (#61)
    // -----------------------------------------------------------------

    struct SecretForm {
        password: TextInputState,
    }

    impl DeclarativeApp for SecretForm {
        fn view(&self, ctx: &ViewContext) -> Element {
            sabitori_core::div()
                .flex_col()
                .w_full()
                .h_full()
                .child(text_input(ctx, "password", &self.password, &Form::style()))
        }
    }

    fn secret_field() -> Harness<SecretForm> {
        crate::clipboard::test_clear();
        let mut h = Harness::new(
            SecretForm { password: TextInputState::new_secure("パスワード") },
            400.0,
            200.0,
        );
        h.frame();
        h.click("password");
        h.text("hunter2");
        h.key(Key::A, primary()); // 全選択
        h
    }

    /// **⌘C で平文がクリップボードへ出ない。** 画面が ● でも、コピーできて
    /// しまえば隠した意味が無い。
    #[test]
    fn a_secure_field_does_not_copy_its_plaintext() {
        let mut h = secret_field();
        // 「触っていない」ことを見たいので、目印を入れてから押す。
        crate::clipboard::write_text("前に入れたもの");

        h.key(Key::C, primary());

        assert_eq!(
            crate::clipboard::read_text().as_deref(),
            Some("前に入れたもの"),
            "クリップボードは触られていないこと (空文字で潰すのも駄目)"
        );
        assert_eq!(h.app().password.text(), "hunter2");
    }

    /// ⌘X も同じ。しかも**本文を消してもいけない** — 「切り取ったのに
    /// どこにも残っていない」が一番たちが悪い (issue #33 と同じ形)。
    #[test]
    fn a_secure_field_does_not_cut_either() {
        let mut h = secret_field();

        h.key(Key::X, primary());

        assert_eq!(crate::clipboard::read_text(), None);
        assert_eq!(h.app().password.text(), "hunter2", "消してもいない");
    }

    /// 貼り付けは通る。パスワード管理ソフトから貼れないと実用にならない。
    #[test]
    fn a_secure_field_still_accepts_paste() {
        crate::clipboard::test_clear();
        crate::clipboard::write_text("s3cret");
        let mut h = Harness::new(
            SecretForm { password: TextInputState::new_secure("パスワード") },
            400.0,
            200.0,
        );
        h.frame();
        h.click("password");

        h.key(Key::V, primary());

        assert_eq!(h.app().password.text(), "s3cret");
    }

    /// 伏字の欄に焦点があるあいだ、プラットフォームの IME を止める。
    /// 変換中の文字列は preedit として**平文のまま**欄に出るため。
    #[test]
    fn the_ime_is_off_while_a_secure_field_has_focus() {
        let mut h = secret_field();
        assert!(h.state.focused_field_is_secure());

        // 焦点を外せば戻る。
        h.click("password");
        h.state.focused_id = None;
        assert!(!h.state.focused_field_is_secure());
    }

    /// 伏字の欄の**途中を押したら、そこにキャレットが立つ**こと。
    ///
    /// 表示は ● の並びで、本文とバイト位置が一致しない。測った桁を本文へ
    /// 戻し損ねると、押した所と違う場所に文字が入る (アプリ側の回避策では
    /// 「キャレットが常に末尾」になっていた)。
    #[test]
    fn clicking_inside_a_secure_field_lands_on_the_right_character() {
        let mut h = Harness::new(
            SecretForm { password: TextInputState::new_secure("パスワード") },
            400.0,
            200.0,
        );
        h.frame();
        h.click("password");
        h.text("hunter2");
        h.frame();

        // StubMeasure は 1 文字 = font_size * 0.5 = 7px。padding は 8px。
        let rect = h.rect_of("password").expect("password");
        h.click_at(rect.origin.x + 8.0 + 7.0 * 3.0 + 1.0, rect.center().y);
        h.frame();

        h.text("X");
        assert_eq!(h.app().password.text(), "hunXter2");
    }

    /// 選択が無ければクリップボードは書き換えない。 「⌘C を押したら手元の
    /// コピー内容が空文字で消えた」 を防ぐ。
    #[test]
    fn copy_without_a_selection_leaves_the_clipboard_alone() {
        crate::clipboard::test_clear();
        crate::clipboard::write_text("前に入れたもの");
        let mut h = Harness::new(Form::new(), 400.0, 200.0);
        h.frame();
        h.click("name");
        h.text("abcd"); // 打っただけ。 選択はしていない。

        h.key(Key::C, primary());
        h.key(Key::X, primary());

        assert_eq!(crate::clipboard::read_text().as_deref(), Some("前に入れたもの"));
        assert_eq!(h.app().name.text(), "abcd");
    }

    /// 欄にフォーカスが無いときの ⌘X は**何もしない**。 画面の視覚選択は
    /// 読み取り専用なので、 消せないものを「切り取った」ことにはしない。
    #[test]
    fn cut_without_a_focused_field_does_nothing() {
        crate::clipboard::test_clear();
        crate::clipboard::write_text("前に入れたもの");
        let mut h = Harness::new(Form::new(), 400.0, 200.0);
        h.frame();

        h.key(Key::X, primary());

        assert_eq!(crate::clipboard::read_text().as_deref(), Some("前に入れたもの"));
    }
}

#[cfg(test)]
mod extra_window_tests {
    use super::*;

    fn keys(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// 何も宣言していないアプリが、余計なウィンドウ操作を食らわないこと。
    #[test]
    fn nothing_declared_nothing_live_is_a_no_op() {
        let plan = plan_extras(&[], &[]);
        assert_eq!(plan.close, Vec::<String>::new());
        assert_eq!(plan.reuse, Vec::<bool>::new());
    }

    /// 初回 (resumed 直後) は全部が新規。
    #[test]
    fn every_key_is_new_when_nothing_is_live() {
        let plan = plan_extras(&keys(&["hud", "panel"]), &[]);
        assert!(plan.close.is_empty());
        assert_eq!(plan.reuse, vec![false, false]);
    }

    /// ディスプレイが 1 枚抜けた形。宣言から消えた key の窓だけが閉じる。
    #[test]
    fn a_key_that_vanished_from_the_list_is_closed() {
        let plan = plan_extras(&keys(&["hud"]), &keys(&["hud", "panel"]));
        assert_eq!(plan.close, keys(&["panel"]));
        assert_eq!(plan.reuse, vec![true]);
    }

    /// 全部消えた形 (最後のディスプレイが抜けた等)。
    #[test]
    fn declaring_nothing_closes_everything() {
        let plan = plan_extras(&[], &keys(&["hud", "panel"]));
        assert_eq!(plan.close, keys(&["hud", "panel"]));
        assert!(plan.reuse.is_empty());
    }

    /// **並べ替えは作り直しではない。**
    ///
    /// key が同一性であって順番ではない、という約束の本体。ここが崩れると、
    /// アプリが `extra_windows()` の順を入れ替えただけで GPU サーフェスと
    /// 3D シーンが毎フレーム捨てられる。
    #[test]
    fn reordering_the_list_moves_nothing() {
        let plan = plan_extras(&keys(&["panel", "hud"]), &keys(&["hud", "panel"]));
        assert!(plan.close.is_empty(), "並べ替えただけで窓を閉じてはいけない");
        assert_eq!(plan.reuse, vec![true, true]);
    }

    /// 増減が同時に起きる形 — 外部ディスプレイの差し替え。
    #[test]
    fn a_swap_closes_the_old_and_builds_the_new() {
        let plan = plan_extras(&keys(&["hud", "external-2"]), &keys(&["hud", "external-1"]));
        assert_eq!(plan.close, keys(&["external-1"]));
        assert_eq!(plan.reuse, vec![true, false]);
    }

    /// key が重複した場合、2 つ目は自前の窓を持てない。
    ///
    /// 使い回しを 1 回に限らないと、2 つ目の spec が 1 つ目と同じ窓を動かして
    /// 「宣言したのに出てこない窓」ができる。作りに行かせて、アプリ側が
    /// key の重複に気付けるようにする。
    #[test]
    fn a_duplicated_key_is_only_reused_once() {
        let plan = plan_extras(&keys(&["hud", "hud"]), &keys(&["hud"]));
        assert!(plan.close.is_empty());
        assert_eq!(plan.reuse, vec![true, false]);
    }

    /// `extras` は HashMap なので `live` の順は不定。plan がそれに依存しないこと。
    #[test]
    fn the_plan_does_not_depend_on_the_order_live_windows_arrive_in() {
        let a = plan_extras(&keys(&["hud"]), &keys(&["panel", "aux", "hud"]));
        let b = plan_extras(&keys(&["hud"]), &keys(&["aux", "hud", "panel"]));
        assert_eq!(a, b);
        assert_eq!(a.close, keys(&["aux", "panel"]));
    }

    /// 既定では誰も再構成を要求しない (既存アプリが影響を受けない)。
    #[test]
    fn reconcile_is_opt_in() {
        struct Plain;
        impl DeclarativeApp for Plain {
            fn view(&self, _ctx: &ViewContext) -> Element {
                sabitori_core::element::div()
            }
        }
        assert!(!Plain.take_window_reconcile());
    }
}

/// 「描くべきか」の判定 — 既定を lazy にした以上、 **描かれない条件**の方が
/// 本番の挙動を決める ([#53](https://github.com/Mutafika/sabitori/issues/53))。
#[cfg(test)]
mod draw_gate_tests {
    use super::*;
    use crate::testing::Harness;
    use sabitori_widgets::{text_input, TextInputState, TextInputStyle};

    /// #99 の予約一覧。priority の付いた列を、幅に応じて出し入れする表。
    struct Reservations(sabitori_widgets::TableState);

    impl Reservations {
        fn new() -> Self {
            use sabitori_widgets::{Cell, TableColumn, TableState};
            let mut t = TableState::new(vec![
                TableColumn::fixed("予約番号", 140.0),
                TableColumn::flex("顧客").min(110.0),
                TableColumn::flex("車両").min(110.0).priority(1),
                TableColumn::fixed("開始", 140.0),
                TableColumn::fixed("終了", 140.0).priority(2),
                TableColumn::fixed("見積額", 100.0).priority(3),
                TableColumn::fixed("状態", 90.0),
            ]);
            t.set_rows((0..20).map(|_| (0..7).map(|c| Cell::text(format!("c{c}"))).collect()).collect());
            Self(t)
        }
    }

    impl DeclarativeApp for Reservations {
        fn view(&self, ctx: &sabitori_core::ViewContext) -> Element {
            let style = sabitori_widgets::TableStyle::default_dark();
            sabitori_widgets::table(ctx, "r", &self.0, &style).w_full().h_full()
        }
    }

    fn shows(h: &Harness<Reservations>, label: &str) -> bool {
        h.text_rect(label).is_some()
    }

    /// **測れた大きさで出し方が変わるなら、入力が無くてももう 1 枚描く** (#99)。
    ///
    /// lazy_render は入力が無いと次を描かない。表は前のフレームの幅で列を
    /// 決めるので、開いた直後と窓の幅を変えた直後の「1 つ前の出し方」が
    /// 最後の 1 枚として残っていた。Harness の `settle` は回し切ってしまうので
    /// 1 枚ずつ回して、各フレームの後で「次を描くか」を見る。
    #[test]
    fn a_table_that_measured_a_new_width_draws_once_more() {
        // 表 700px: 固定 610 + 下限 220 = 830 は入らない。見積額 (3)・終了 (2) を
        // 隠して 590 で収まる。issue の画面 (サイドバーの横の表) と同じ出し方。
        let mut h = Harness::new(Reservations::new(), 700.0, 600.0);

        // 開いた直後: まだ測れていないので全部出す。ここで止まると横スクロールのまま。
        h.frame();
        assert!(shows(&h, "見積額"), "前提: 1 枚目は全部の列");
        assert!(h.state.relayout_pending, "開いた直後、測れた幅で組み直す 1 枚が要る");

        // 組み直した 1 枚: 測れた幅で終了・見積額が隠れ、状態が見える。
        h.frame();
        assert!(!shows(&h, "見積額") && !shows(&h, "終了") && shows(&h, "状態"));
        // 列を隠したので中身の幅が変わった — それを見るためにもう 1 枚だけ組み、
        // そこで止まる (出し方は変わらない)。
        settle_relayout(&mut h);
        assert!(!shows(&h, "見積額") && shows(&h, "状態"), "組み直しで出し方が揺れた");

        // 窓を広げた直後: 古い幅で決めた出し方のまま組まれる。もう 1 枚要る。
        h.resize(1320.0, 600.0);
        h.frame();
        assert!(h.state.relayout_pending, "幅が変わった直後、組み直す 1 枚が要る");
        h.frame();
        assert!(shows(&h, "見積額") && shows(&h, "終了"), "広げたのに列が戻らない");
        settle_relayout(&mut h);
        assert!(shows(&h, "見積額"));
    }

    /// 入力無しで、ランタイムが自分で求める分だけ回す。止まらなければ落とす。
    fn settle_relayout(h: &mut Harness<Reservations>) {
        for _ in 0..crate::scroll_sync::MAX_RELAYOUT_STREAK {
            if !h.state.relayout_pending {
                return;
            }
            h.frame();
        }
        assert!(!h.state.relayout_pending, "落ち着かずに描き直しを求め続けている");
    }

    /// **アニメで幅が変わり続けた後も、最後の 1 枚を組み直す** (#99 のレビュー)。
    ///
    /// 仕切りのドラッグやサイドバーの開閉では、表の幅が毎フレーム変わる。その間
    /// 食い違いの回数を積むと上限に張り付き、アニメが止まった最後の 1 枚で
    /// 食い違っても次を求めない — #99 と同じ「古い出し方で止まる」がアニメの後に
    /// 残る。ほかの理由 (入力・アニメ) で描いているフレームでは数え直す。
    #[test]
    fn after_an_animated_resize_the_last_frame_is_still_relaid_out() {
        let mut h = Harness::new(Reservations::new(), 700.0, 600.0);
        // アニメの最中: 幅が毎フレーム変わり、描く理由はアニメ。
        let animating = DrawGate { lazy: true, runtime_animating: true, ..DrawGate::default() };
        for i in 0..10 {
            h.resize(700.0 + 40.0 * i as f32, 600.0);
            h.frame();
            h.state.note_draw_gate(&animating);
        }
        // アニメが止まった最後の 1 枚。これも古い幅で組まれているので、次が要る。
        h.resize(1320.0, 600.0);
        h.frame();
        assert!(h.state.relayout_pending, "アニメの後の最後の 1 枚を組み直さない");
        settle_relayout(&mut h);
        assert!(shows(&h, "見積額") && shows(&h, "終了"), "広げたのに列が戻らない");
    }

    /// ほかの理由があるかどうか。食い違いだけ (と、見えていないこと) は数えない。
    #[test]
    fn relayout_alone_is_not_another_reason() {
        assert!(!DrawGate { lazy: true, relayout_pending: true, ..DrawGate::default() }.has_other_reason());
        assert!(DrawGate { lazy: true, dirty: true, ..DrawGate::default() }.has_other_reason());
        assert!(DrawGate { lazy: true, runtime_animating: true, ..DrawGate::default() }.has_other_reason());
        assert!(DrawGate { lazy: false, ..DrawGate::default() }.has_other_reason(), "毎フレーム描く設定");
    }

    /// 揺れ続ける木でも、入力無しに描き続けない (続けては MAX_RELAYOUT_STREAK 回まで)。
    #[test]
    fn a_layout_that_never_settles_stops_asking_for_frames() {
        use std::cell::Cell;
        // 見た幅で自分の幅を変える (毎回 1px 狭くする) = 絶対に落ち着かない枠。
        struct Shrinking(Cell<f32>);
        impl DeclarativeApp for Shrinking {
            fn view(&self, ctx: &sabitori_core::ViewContext) -> Element {
                let w = ctx.scroll_info("p").map_or(300.0, |i| i.viewport_width - 1.0);
                self.0.set(w);
                sabitori_core::div().child(
                    sabitori_core::div().scroll("p").w(sabitori_core::Dimension::Px(w)).h(sabitori_core::Dimension::Px(100.0)),
                )
            }
        }
        let mut h = Harness::new(Shrinking(Cell::new(0.0)), 800.0, 600.0);
        let mut asked = 0;
        for _ in 0..10 {
            h.frame();
            if h.state.relayout_pending {
                asked += 1;
            }
        }
        assert!(
            asked <= crate::scroll_sync::MAX_RELAYOUT_STREAK as usize,
            "落ち着かない木で {asked} 回も描き直しを求めた"
        );
    }

    /// 何も起きていない lazy フレーム。 ここから 1 つずつ立てて見る。
    fn idle() -> DrawGate {
        DrawGate { lazy: true, ..DrawGate::default() }
    }

    #[test]
    fn idle_lazy_frame_is_not_drawn() {
        assert!(!idle().must_draw(), "何も起きていない lazy フレームは描かない");
    }

    /// `lazy_render` を切ったら、 他が全部静まっていても描く。
    /// 0.8.0 までの既定の挙動で、 明示的な opt-out として残っている。
    #[test]
    fn opting_out_of_lazy_draws_unconditionally() {
        assert!(DrawGate { lazy: false, ..DrawGate::default() }.must_draw());
    }

    /// 描く理由 1 つ: 名前と、それを立てる操作。
    type Reason = (&'static str, fn(&mut DrawGate));

    /// 描く理由は 9 つあり、 **どれ 1 つでも欠けると画面が止まる**。
    /// 表にして 1 本ずつ立て、 全部が単独で効くことを見る。
    #[test]
    fn every_reason_draws_on_its_own() {
        let reasons: [Reason; 9] = [
            ("入力が来た", |g| g.dirty = true),
            ("アプリが poll_dirty で名乗った", |g| g.app_dirty = true),
            ("アプリが is_animating で名乗った", |g| g.app_animating = true),
            ("ランタイムのアニメーターが動いている", |g| g.runtime_animating = true),
            ("キャレットが点滅している", |g| g.caret_blinking = true),
            ("アトラスの復帰待ち", |g| g.atlas_recover_pending = true),
            ("読んでいた画像が届いた", |g| g.images_arrived = true),
            ("裏のタスクの結果が届いた", |g| g.tasks_arrived = true),
            ("測れた大きさが view の見た値と違う", |g| g.relayout_pending = true),
        ];
        for (why, set) in reasons {
            let mut g = idle();
            set(&mut g);
            assert!(g.must_draw(), "{why} のに描かれない");
        }
    }

    /// 主窓が別窓に完全に覆われても、別窓は描き直す (ファイラの Quick Look が
    /// 主窓より大きいと、中身が替わらず固まって見えた)。
    #[test]
    fn an_occluded_main_still_lets_extras_redraw() {
        let mut g = idle();
        g.occluded = true;
        g.tasks_arrived = true;
        assert!(!g.must_draw(), "主窓は描かない");
        assert!(g.extras_only(true), "別窓は描く");
        assert!(!g.extras_only(false), "別窓が無ければ何もしない");
        g.tasks_arrived = false;
        assert!(!g.extras_only(true), "理由が無ければ描かない");
        g.occluded = false;
        g.dirty = true;
        assert!(!g.extras_only(true), "主窓が見えていれば普段の道 (must_draw) で描く");
    }

    /// iOS の裏: 裏に回った直後の 1 周と起こされたときだけ回し、あとは休む。
    /// (休む周回が時刻を予約しないことは、呼ぶ側の `ControlFlow::Wait`。)
    #[test]
    fn a_backgrounded_ios_app_runs_once_then_only_when_woken() {
        assert!(!nap_in_background(false, false), "裏に回った直後は、寝ていても 1 周回す");
        assert!(nap_in_background(true, false), "その後は、ほかの理由で起きても休む");
        assert!(!nap_in_background(true, true), "`wake` で起こされたら回す");
    }

    /// **見えていない窓では、どの理由があっても描かない** (#79)。
    ///
    /// 最小化したまま出力を出し続ける端末アプリが、誰も見ていない絵を
    /// 125Hz で描き続けていた (既定のフレーム間隔 8ms + vsync 無し)。
    #[test]
    fn an_occluded_window_draws_for_no_reason_at_all() {
        let reasons: [Reason; 9] = [
            ("入力が来た", |g| g.dirty = true),
            ("アプリが poll_dirty で名乗った", |g| g.app_dirty = true),
            ("アプリが is_animating で名乗った", |g| g.app_animating = true),
            ("ランタイムのアニメーターが動いている", |g| g.runtime_animating = true),
            ("キャレットが点滅している", |g| g.caret_blinking = true),
            ("アトラスの復帰待ち", |g| g.atlas_recover_pending = true),
            ("読んでいた画像が届いた", |g| g.images_arrived = true),
            ("裏のタスクの結果が届いた", |g| g.tasks_arrived = true),
            ("測れた大きさが view の見た値と違う", |g| g.relayout_pending = true),
        ];
        for (why, set) in reasons {
            let mut g = idle();
            g.occluded = true;
            set(&mut g);
            assert!(!g.must_draw(), "隠れているのに描いている ({why})");
        }
    }

    /// **`lazy_render` を切っていても描かない。** あれは「毎フレーム描いて
    /// ほしい」であって「見えない窓も描いてほしい」ではない。
    #[test]
    fn opting_out_of_lazy_does_not_override_occlusion() {
        assert!(!DrawGate { lazy: false, occluded: true, ..DrawGate::default() }.must_draw());
    }

    /// 見えるようになったら、溜まっていた理由でそのまま描く。
    #[test]
    fn coming_back_into_view_draws_what_piled_up() {
        let mut g = idle();
        g.dirty = true;
        g.occluded = true;
        assert!(!g.must_draw());
        g.occluded = false;
        assert!(g.must_draw(), "見えたのに描き直さない");
    }
    fn style() -> TextInputStyle {
        TextInputStyle {
            bg: sabitori_core::Color::from_hex("#202020"),
            border: sabitori_core::Color::from_hex("#404040"),
            text: sabitori_core::Color::WHITE,
            placeholder: sabitori_core::Color::from_hex("#808080"),
            font_size: 14.0,
            radius: 4.0,
            padding: 8.0,
            focus_border: None,
            caret: None,
            preedit: None,
            selection: None,
        }
    }

    /// `view()` しか実装していないアプリ。 既定が lazy になって最初に
    /// 割を食う立場で、 テキスト欄をただ置いただけのもの。
    struct BareField {
        name: TextInputState,
    }

    impl DeclarativeApp for BareField {
        fn view(&self, ctx: &ViewContext) -> Element {
            text_input(ctx, "name", &self.name, &style())
        }
    }

    fn bare() -> Harness<BareField> {
        let mut h = Harness::new(BareField { name: TextInputState::new("名前") }, 400.0, 200.0);
        h.frame();
        h
    }

    /// **本題。** 組み込みのテキスト欄はキャレットが点滅していて、 位相を
    /// 進めるのはランタイム側 (`advance`) — アプリには名乗る手段が無い。
    /// ここを拾わないと、 `view()` だけ書いたアプリが「キャレットの止まった
    /// テキスト欄」になる。
    #[test]
    fn focused_managed_field_keeps_the_frame_alive() {
        let mut h = bare();
        assert!(!h.state.caret_blinking(), "フォーカス前は点滅していない");

        h.click("name");
        assert_eq!(h.focused_id(), Some("name"));
        assert!(h.state.caret_blinking(), "フォーカス中の欄はキャレットが点滅する");
    }

    /// フォーカスが外れたら止まる。 「点滅していることにして描き続ける」
    /// のでは既定を lazy にした意味が無い。
    #[test]
    fn blurring_the_field_lets_the_loop_park_again() {
        let mut h = bare();
        h.click("name");
        assert!(h.state.caret_blinking());

        h.click_at(390.0, 190.0); // 欄の外
        assert_eq!(h.focused_id(), None);
        assert!(!h.state.caret_blinking(), "フォーカスが外れたら点滅も止まる");
    }

    /// 触っていないアプリは本当に静まっている。 ここが `true` に張り付くと
    /// `settle` が毎回上限まで回り、 lazy の意味も無くなる。
    #[test]
    fn an_untouched_app_is_genuinely_idle() {
        let h = bare();
        assert!(!h.state.runtime_animating(), "何もしていないのにアニメーション扱い");
        assert!(!h.state.caret_blinking());
    }

    /// キャレットは収束しないので `is_animating` (= `settle` の打ち切り判定)
    /// には**入れない**。 入れるとフォーカス中のテスト全部が上限まで回る。
    #[test]
    fn caret_does_not_stall_settle() {
        let mut h = bare();
        h.click("name");
        assert!(h.state.caret_blinking());
        assert!(h.settle() < 120, "キャレット点滅で settle が待ち切れなくなっている");
    }
}

/// 掴めるスクロールバー（`.scrollbar_grab`）。
///
/// 帯はランタイムが描いているのに、掴みは長いあいだアプリ側の仕事だった
/// （消費側が `build.rs` の寸法を写して、押しを自分で拾っていた）。**描く側と
/// 掴む側が同じ1つの幾何を使う**のがここの主題なので、試しも
/// 「押した所へ実際に送られたか」で測る。
#[cfg(test)]
mod scrollbar_tests {
    use super::*;
    use crate::testing::Harness;
    use sabitori_core::element::{div, text, Px};
    use sabitori_core::Color;

    const LANE: f32 = 14.0;
    const IDLE: Color = Color::new(0.2, 0.2, 0.3, 1.0);
    const HOVER: Color = Color::new(0.6, 0.6, 0.8, 1.0);
    const HELD: Color = Color::new(0.4, 0.6, 1.0, 1.0);

    #[derive(Default)]
    struct Pane {
        /// 帯の下に居る物が押されたら記録する ── 掴んだだけで押されては困る。
        pressed: std::cell::RefCell<Vec<String>>,
        /// menu を開いているか（`overlay_view` が幕を張る）。
        menu: bool,
        /// 掴めるようにするか。
        grab: bool,
    }

    impl DeclarativeApp for Pane {
        fn view(&self, _ctx: &ViewContext) -> Element {
            let rows: Vec<Element> = (0..40)
                .map(|i| {
                    div()
                        .id(format!("row-{i}"))
                        .w_full()
                        .h(Px(40.0))
                        .child(text(format!("row {i}")))
                })
                .collect();
            let mut pane = div()
                .scroll("list")
                .id("list")
                .flex_col()
                .w(Px(300.0))
                .h(Px(200.0))
                .scrollbar(IDLE);
            if self.grab {
                pane = pane.scrollbar_grab(LANE).scrollbar_lit(HOVER, HELD);
            }
            div().w(Px(400.0)).h(Px(300.0)).child(pane.children(rows))
        }

        fn overlay_view(&self, _ctx: &ViewContext) -> Option<Element> {
            self.menu.then(|| {
                div()
                    .id("menu-backdrop")
                    .w(Px(400.0))
                    .h(Px(300.0))
                    .child(div().id("menu-item").w(Px(100.0)).h(Px(30.0)))
            })
        }

        fn on_click(&mut self, id: &str) {
            self.pressed.borrow_mut().push(id.to_string());
        }
    }

    fn pane(grab: bool) -> Harness<Pane> {
        let mut h = Harness::new(Pane { grab, ..Default::default() }, 400.0, 300.0);
        h.frame();
        h
    }

    /// 帯の中の x（右端から 3px 内側）。
    fn lane_x(h: &Harness<Pane>) -> f32 {
        let r = h.rect_of("list").expect("面が無い");
        r.origin.x + r.size.width - 3.0
    }

    /// ★**押した所へ送る。**帯の空いた所を押せばそこへ飛び、掴んだまま引けば付いてくる。
    #[test]
    fn pressing_the_lane_sends_the_pane_to_the_finger() {
        let mut h = pane(true);
        let x = lane_x(&h);

        h.press_at(x, 160.0); // 帯の下の方
        let far = h.scroll_y("list").expect("面が登録されていない");
        assert!(far > 0.0, "押した所へ送っていない: {far}");

        h.move_to(x, 40.0); // 上へ引く
        let near = h.scroll_y("list").unwrap();
        assert!(near < far, "引いた向きへ動いていない: {far} -> {near}");

        // ★離したら終わり ── その後の指の動きは付いてこない。
        h.release();
        h.move_to(x, 190.0);
        let after = h.scroll_y("list").unwrap();
        assert!((after - near).abs() < 0.5, "離した後も付いてくる: {near} -> {after}");
    }

    /// ★つまみを摘まんだら**指から逃げない** ── 掴んだ所が動かない。
    #[test]
    fn grabbing_the_thumb_keeps_the_point_it_was_grabbed_by() {
        let mut h = pane(true);
        let x = lane_x(&h);
        // 途中まで送っておく。
        h.scroll("list", 400.0);
        h.frame();
        let was = h.scroll_y("list").unwrap();
        assert!(was > 100.0, "先に送れていない: {was}");

        let bar = h.build().scroll_bars().into_iter().find(|b| b.id == "list").expect("帯が無い");
        let (top, thumb_h) = bar.thumb(was);
        h.press_at(x, bar.rect.origin.y + top + thumb_h / 2.0);

        let now = h.scroll_y("list").unwrap();
        assert!((now - was).abs() < 1.0, "摘まんだだけで飛んだ: {was} -> {now}");
    }

    /// ★掴んだ押しは**下へ渡らない** ── 一覧なら絵が選ばれ、行なら開いてしまう。
    #[test]
    fn grabbing_the_bar_does_not_press_what_is_under_it() {
        let mut h = pane(true);
        let x = lane_x(&h);
        h.press_at(x, 100.0);
        h.release();

        assert!(
            h.app().pressed.borrow().is_empty(),
            "帯を掴んだだけで押された: {:?}",
            h.app().pressed.borrow()
        );
    }

    /// ★`.scrollbar_grab` を書いていない帯は**印のまま** ── 今までの絵が変わらない。
    #[test]
    fn a_bar_without_grab_is_still_just_paint() {
        let mut h = pane(false);
        let x = lane_x(&h);
        h.press_at(x, 160.0);

        assert_eq!(h.scroll_y("list"), Some(0.0), "掴めないはずの帯で送られた");
        assert!(!h.app().pressed.borrow().is_empty(), "押しが下へ渡っていない");
    }

    /// ★menu が開いている間は帯を掴まない。
    ///
    /// overlay は幕を張っていて、押しは menu を閉じる物。掴めてしまうと
    /// **menu を開いたまま後ろの面が動く**。
    #[test]
    fn an_open_overlay_takes_the_press_back_from_the_lane() {
        let mut h = pane(true);
        h.app_mut().menu = true;
        h.frame();
        let x = lane_x(&h);

        h.press_at(x, 160.0);

        assert_eq!(h.scroll_y("list"), Some(0.0), "幕の下で面が動いた");
    }

    /// ★指が乗ったら色が変わり、掴むともう一段変わる。
    ///
    /// **掴める物は掴める顔をしている**ための物。描かれている帯は4pxしかないので、
    /// 地の色のままだと面の縁と見分けが付かない。
    #[test]
    fn the_bar_lights_up_under_the_finger() {
        let mut h = pane(true);
        let x = lane_x(&h);
        let paint = |h: &Harness<Pane>| {
            let r = h.rect_of("list").expect("面が無い");
            let bar_x = r.origin.x + r.size.width - sabitori_core::scrollbar::BAR_INSET;
            h.build()
                .render_list
                .commands
                .iter()
                .find_map(|cmd| match cmd {
                    sabitori_core::render_list::RenderCommand::Rect(d)
                        if (d.rect.size.width - sabitori_core::scrollbar::BAR_W).abs() < 0.01
                            && (d.rect.origin.x - bar_x).abs() < 0.01 =>
                    {
                        Some(d.fill_color)
                    }
                    _ => None,
                })
                .expect("帯が描かれていない")
        };

        assert_eq!(paint(&h).to_array(), IDLE.to_array(), "素の色が違う");

        h.move_to(x, 100.0);
        h.frame();
        assert_eq!(paint(&h).to_array(), HOVER.to_array(), "指が乗っても変わらない");

        h.press_at(x, 100.0);
        h.frame();
        assert_eq!(paint(&h).to_array(), HELD.to_array(), "掴んでも変わらない");

        h.release();
        h.move_to(10.0, 10.0);
        h.frame();
        assert_eq!(paint(&h).to_array(), IDLE.to_array(), "明かりが消えない");
    }
}

/// `SABITORI_FRAME_STATS=1` のとき、2 秒ごとに描いたフレームの内訳を stderr に出す
/// (間隔 = 描画の開始どうしの間、組み = view + レイアウト、描画 = 平坦化〜提出、
/// 待ち = 描画先 (drawable) を待った分。描画に含まれる)。
mod frame_stats {
    use std::cell::RefCell;
    use web_time::Instant;

    #[derive(Default)]
    struct Stats {
        since: Option<Instant>,
        last_start: Option<Instant>,
        requested: Option<Instant>,
        gap: Vec<f32>,
        delay: Vec<f32>,
        build: Vec<f32>,
        render: Vec<f32>,
        acquire: Vec<f32>,
    }

    thread_local!(static STATS: RefCell<Stats> = RefCell::new(Stats::default()));

    fn enabled() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var("SABITORI_FRAME_STATS").is_ok_and(|v| v != "0"))
    }

    /// `request_redraw` を出した時刻 (描き始めるまでの遅れを測る)。
    pub(super) fn note_request() {
        if enabled() {
            STATS.with(|s| {
                s.borrow_mut().requested.get_or_insert_with(Instant::now);
            });
        }
    }

    pub(super) fn record(start: Instant, built: Instant, acquire_ms: f32) {
        if !enabled() {
            return;
        }
        let ms = |a: Instant, b: Instant| (b - a).as_secs_f32() * 1000.0;
        let now = Instant::now();
        STATS.with(|s| {
            let mut s = s.borrow_mut();
            let since = *s.since.get_or_insert(start);
            if let Some(prev) = s.last_start.replace(start) {
                s.gap.push(ms(prev, start));
            }
            if let Some(r) = s.requested.take() {
                s.delay.push(ms(r, start));
            }
            s.build.push(ms(start, built));
            s.render.push(ms(built, now));
            s.acquire.push(acquire_ms);
            let secs = (now - since).as_secs_f32();
            if secs < 2.0 {
                return;
            }
            let q = |v: &mut Vec<f32>| -> String {
                if v.is_empty() {
                    return "-".into();
                }
                v.sort_by(|a, b| a.total_cmp(b));
                let n = v.len();
                format!("{:.1}/{:.1}/{:.1}", v[n / 2], v[n * 95 / 100], v[n - 1])
            };
            let n = s.build.len();
            let (gap, delay, build, render, acquire) =
                (q(&mut s.gap), q(&mut s.delay), q(&mut s.build), q(&mut s.render), q(&mut s.acquire));
            eprintln!(
                "[sabitori] {n} frames / {secs:.1}s ({:.0}fps) p50/p95/max ms: 間隔 {gap} 依頼→開始 {delay} 組み {build} 描画 {render} (うち待ち {acquire})",
                n as f32 / secs
            );
            *s = Stats { last_start: s.last_start, ..Stats::default() };
        });
    }
}

/// 離しを取りこぼして残ったつかみを、ボタンを押していないのに窓の外へ持ち出さない。
///
/// ファイラでダブルクリックしてファイルを開くと、開いたアプリが前に出て、離しが
/// 窓に戻ってこないことがある。残ったつかみが 5px 動いただけで生き返り、窓の外へ
/// 出た瞬間に `on_drag_out` → OS のドラッグがその場で落ち、Finder がファイルを
/// デスクトップへ移していた。
#[cfg(test)]
mod stale_drag_tests {
    use super::*;
    use sabitori_core::element::{div, Px};

    #[derive(Default)]
    struct Filer {
        outs: Vec<String>,
        focus: Vec<bool>,
    }

    impl DeclarativeApp for Filer {
        fn view(&self, _ctx: &ViewContext) -> Element {
            sabitori_core::div()
        }
        fn on_drag_out(&mut self, data: &str) {
            self.outs.push(data.to_owned());
        }
        fn on_window_focus(&mut self, focused: bool) {
            self.focus.push(focused);
        }
    }

    /// つかめる行の上で押した (離しはまだ)。
    fn pressed_on_row() -> AppState<Filer> {
        let mut state = AppState::new(Filer::default());
        let root = div()
            .w(Px(400.0))
            .h(Px(300.0))
            .child(div().id("row").draggable("sel").w(Px(400.0)).h(Px(40.0)));
        state.last_build = Some(sabitori_core::build::build_tree(&root, 400.0, 300.0));
        state.primary_input = PrimaryInput::Mouse;
        state.pointer_moved_to(20.0, 20.0);
        state.press_primary();
        state
    }

    #[test]
    fn losing_focus_while_pressed_lets_go_of_the_grab() {
        let mut state = pressed_on_row();
        // 開いたアプリが前に出た。離しはこの窓に来ない。
        state.window_focus_changed(false);
        state.pointer_moved_to(60.0, 20.0);
        assert!(!state.drag_manager.is_active(), "押していないのに動かしただけでつかんだ");
        state.drag_left_window(true);
        assert!(state.app.outs.is_empty(), "持ち出した");
        assert_eq!(state.app.focus, [false], "アプリにも知らせる");
    }

    #[test]
    fn a_grab_is_not_carried_out_when_the_button_is_up() {
        let mut state = pressed_on_row();
        state.pointer_moved_to(60.0, 20.0);
        assert!(state.drag_manager.is_active(), "5px 動かしてつかんだ");
        // 離しを取りこぼしたまま窓の外へ。OS は押していないと言う。
        state.drag_left_window(false);
        assert!(state.app.outs.is_empty(), "押していないのに持ち出した");
        assert!(!state.drag_manager.is_active());
        // 戻ってきて動かしても、つかんでいない。
        state.pointer_moved_to(100.0, 20.0);
        assert!(!state.drag_manager.is_active());
    }

    #[test]
    fn a_half_grab_is_dropped_when_leaving_with_the_button_up() {
        let mut state = pressed_on_row();
        // まだ 5px 動いていない (つかみかけ) まま外へ出た。
        state.drag_left_window(false);
        state.pointer_moved_to(60.0, 20.0);
        assert!(!state.drag_manager.is_active(), "つかみかけが残って生き返った");
    }

    #[test]
    fn a_grab_with_the_button_held_is_still_carried_out() {
        let mut state = pressed_on_row();
        state.pointer_moved_to(60.0, 20.0);
        state.drag_left_window(true);
        assert_eq!(state.app.outs, ["sel"], "引いて外へ出したら渡す (今までどおり)");
        assert!(!state.drag_manager.is_active(), "OS のドラッグへ渡したら放す");
    }
}
