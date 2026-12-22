// Android 向けの clippy は、`const { .. }` で初期化している `thread_local!` にも
// 「`const` にできる」(missing_const_for_thread_local) と言う。Android の TLS は
// pthread のキーで実装されていて、そちらの展開を clippy が見誤る誤検知 (macOS / Linux /
// wasm では出ない)。書き方は直せないので Android でだけ黙らせる。
#![cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]

pub use sabitori_core::*;
pub use sabitori_gpu::{GpuRenderer, ImageInstance, ImageRenderer, OrbitCamera, RectInstance, SurfaceError};
// sabitori-input の公開項目は全部ここに出す。 部分的に出すと「型は見えるのに、 その型の
// フィールドや戻り値の型が名前で書けない」状態になり、 下流はファサード越しにイベントを
// 構築できなくなる (実際 PointerKind の欠落で下流のビルドが落ちた)。 項目を足したら
// ここにも足すこと — tests/facade.rs がコンパイル時に見張っている。
pub use sabitori_input::{
    ActivePointer, Chord, ClickCounter, Delivery, InputEvent, InputEventKind, InteractionState,
    Key, KeyCommand, Keymap, Modifiers, MouseButton, PointerId, PointerKind, PointerState,
    WheelPhase, BUTTON_MIDDLE,
    BUTTON_PRIMARY, BUTTON_SECONDARY, LINE_DELTA_PX, MOUSE_POINTER_ID, MULTI_CLICK_INTERVAL,
    MULTI_CLICK_SLOP, MULTI_TAP_SLOP,
};
pub use sabitori_layout::{LayoutEngine, LayoutNodeId, LayoutResult};
pub use sabitori_anim::{
    Animated, AnimationMode, ChainedAnimation, EasingFunction, Keyframe, Lerp, RepeatMode, Spring,
    TypewriterState, SpinnerState, ProgressBarState,
    GradientState, WaveState, PulseState, ColorCycleState,
    MotionState, Direction, SplashPreset,
};
pub use sabitori_scene::{NodeId, NodeStyle, NodeTree, UiNode};
pub use sabitori_text::{rotate_glyphs, GlyphInstance, TextRenderer, TextShaper, FONT_SIZE_QUANTUM};
pub use sabitori_widgets::*;
// レイアウト系の型は core (`Element` と `StyleProps` の共通の定義) を出す。
//
// かつては core の `element` と style の `props` が同じ名前の型を 9 個**別々に**
// 定義していて、 ファサードは style 側だけを名前付きで出していた。 その結果
// `use sabitori::Overflow` した値が `div().overflow(..)` に渡せず、
//   expected `sabitori::element::Overflow`, found `sabitori::Overflow`
// という、 名前が同じに見えるのに型が違うエラーになった (issue #24)。
// 0.4.0 で style 側の重複定義を削除し、 core の 1 組に統合済み。
pub use sabitori_style::{Display, Fill, StyleProps, Theme};
pub use sabitori_window::{SabitoriApp, EmbeddedRunner, run};

pub mod bridge;
pub mod declarative;
pub mod scroll_sync;
// 2 ランタイム (declarative / scene) が共有するポインタ解決。 crate 内部専用。
mod runtime_shared;
// 別窓 1 枚ぶんのポインタの状態 (ホバー・管理スクロール)。 crate 内部専用。
mod extra_pointer;
mod overflow_debug;
mod mistakes;
pub mod slider_sync;
pub mod image_runtime;
pub mod hot_reload;
pub(crate) mod input_router;
/// 携帯のソフトキーボードを出す・しまうの判断 (cfg の無い型。CI で試せるように)。
pub(crate) mod keyboard_gate;
pub(crate) mod touch_select;
pub mod scene_app;
/// システムクリップボードの読み書き (issue #20)。
pub mod clipboard;
/// ファイルを選ぶ・保存する (issue #77)。
pub mod files;
/// 確かめのダイアログ (OS 標準の窓)。
pub mod dialog;
/// 非同期の結果を UI に戻す (issue #64)。
pub mod tasks;
/// アプリの回帰テストを窓も GPU も無しで書くための足場 (issue #19)。
pub mod testing;
/// 支援技術 (VoiceOver / NVDA / Orca) へツリーを渡す (#25)。native だけ。
#[cfg(not(target_arch = "wasm32"))]
mod a11y;
/// 実行時にフォントを足す (#75 の 13)。
pub mod fonts;
/// 起動して落ち着いたら PNG を書いて終わる (#69)。native だけ。
#[cfg(not(target_arch = "wasm32"))]
mod screenshot;
/// 画面外に描く (帳票・印刷・画像の書き出し) (#75 の 12)。native だけ。
#[cfg(not(target_arch = "wasm32"))]
pub mod offscreen;
#[cfg(target_os = "macos")]
pub mod macos_drag;
#[cfg(target_os = "macos")]
pub mod macos_blur;
#[cfg(target_os = "macos")]
mod macos_ime;
/// 伏字の欄に焦点があるあいだ、他のアプリに打鍵を見せない。
#[cfg(target_os = "macos")]
mod macos_secure_input;
/// 焦点の無い別窓にも指の動きを届ける (ホバー)。
#[cfg(target_os = "macos")]
mod macos_track;
#[cfg(target_os = "macos")]
mod macos_open;
/// ⌘Q などの「終了」を、終わる前にアプリへ聞く。
#[cfg(target_os = "macos")]
mod macos_quit;
#[cfg(target_os = "ios")]
pub mod ios_keyboard;
/// iPadOS: a mouse / trackpad as a mouse (winit's iOS view makes it a finger).
#[cfg(target_os = "ios")]
mod ios_pointer;
/// iOS: フレームを画面の書き換えの合図 (CADisplayLink) で始め、120Hz を頼む。
#[cfg(target_os = "ios")]
mod ios_frame_clock;
/// Android のソフトキーボードから文字を受け取る (GameActivity)。差分の計算は
/// どこでも試せるように、gate の外に置いてある。
pub mod android_keyboard;
/// Android のマウス・トラックパッドを、指ではなくマウスとして受け取る (winit の
/// Android はどれも指にする)。読み替えはどこでも試せるように、gate の外に置いてある。
pub mod android_pointer;
/// Android の入口: `android_main` で `android::init(app)` を呼んでから `run_*`。
#[cfg(target_os = "android")]
pub use sabitori_window::android;
/// web の打鍵の仕分け (DOM を触らない部分)。wasm でしか動かない `web_ime` から
/// 切り出してあるのは、**CI のテストが走る場所に置く**ため (#81)。
mod web_keys;
/// 起動に失敗したことを画面 (DOM) に出す (#82)。
#[cfg(target_arch = "wasm32")]
pub mod web_error;
/// Web の文字入力の橋渡し (隠し textarea)。日本語 IME・ソフトキーボード・
/// 貼り付けが canvas だけでは届かないため (issue #73)。
#[cfg(target_arch = "wasm32")]
pub mod web_ime;
/// Web の URL と戻るボタン (History) の橋渡し (issue #74)。
#[cfg(target_arch = "wasm32")]
pub mod web_history;
/// よそのスレッドからランタイムを起こす (携帯は描くものが無いと寝るので)。
mod wake;
pub use wake::wake;
/// DOM 起点の出来事でランタイムを起こす口。lazy_render が既定 true なので、
/// これが無いと積んだ入力が誰にも汲まれない (issue #73 / #74)。
#[cfg(target_arch = "wasm32")]
pub mod web_wake;
pub use declarative::{BackdropBlur, CloseReason, DeclarativeApp, ExtraInput, ExtraWindow, ScrollIntent, ScrollShift, UiCapture, run_declarative};
mod titlebar;
pub use titlebar::{Titlebar, WindowGesture};
mod window_resize;
pub use window_resize::{ResizeEdge, ResizeHandles};
pub use tasks::Tasks;
pub use scene_app::SceneApp;
pub use scene_app::run_scene;
pub use sabitori_gpu::{GpuContext, SceneRenderContext, UiOverlayRenderer};
