//! sabitori で書いたアプリに、 窓も GPU も無しで回帰テストを書くための足場。
//!
//! # なぜ要るか
//!
//! 0.4.0 より前、 消費側が使えたのは `build_tree_measured`（純粋なレイアウト）だけ
//! だった。 「このボタンを押したら state がこう変わる」「Tab を押したらフォーカスが
//! ここに移る」 は書けない。 ランタイムはヘッドレスでフレームを回せる作りに
//! なっていたのに、 その入口が `#[cfg(test)]` の中に閉じていた (issue #19)。
//!
//! 実際 issue #1 / #3 / #12 / #14 は**全部「人間が手で動かして気づいた」**で
//! 見つかっている。 いずれも見た目に異常が出ない「黙って効かない」タイプで、
//! 手動確認では見落としやすい。
//!
//! # 使い方
//!
//! ```ignore
//! use sabitori::testing::Harness;
//!
//! let mut h = Harness::new(MyApp::default(), 800.0, 600.0);
//! h.frame();                       // 1 フレーム回す
//! h.click("save");                 // id を指定してクリック
//! assert!(h.app().saved);
//!
//! h.key(Key::Tab, Modifiers::default());
//! assert_eq!(h.focused_id(), Some("name"));
//! ```
//!
//! # 精度について
//!
//! [`Harness::new`] のテキストの計測は実フォントではなく決め打ちのスタブ（1 文字 =
//! `font_size * 0.5` 幅、 1 行 = `font_size` 高、 **折り返さない**）。 環境に
//! インストールされた書体に依存しないので期待値を手で書けるが、 **実物の折り返し
//! とは一致しない**。 「どの要素が居るか」「どの id がクリックされたか」
//! 「state がどう変わったか」を見る用途向け。
//!
//! **文字の折り返しに依る崩れ** (長い文字が枠からはみ出す、 行数が増えて箱が
//! 伸びる) を止めたいときは [`Harness::with_real_text`] を使う。 画面と同じ
//! cosmic-text で測るので、 実機と同じ所で折り返す ([#91])。 寸法は入っている
//! 書体で変わるので、 px の値ではなく「枠に収まっている」「2 行以上ある」の
//! ような関係を assert すること。 文字の箱は [`Harness::text_rect`] で引ける。
//!
//! ```ignore
//! let mut h = Harness::with_real_text(App::offline(), 800.0, 600.0);
//! h.frame();
//! let card = h.rect_of("login-card").unwrap();
//! let msg = h.text_rect("接続できません").unwrap();
//! let right = |r: Rect| r.origin.x + r.size.width;
//! assert!(right(msg) <= right(card), "エラーの文字がカードからはみ出している");
//! ```
//!
//! [#91]: https://github.com/Mutafika/sabitori/issues/91
//!
//! ヘッドレスなので GPU 描画・IME・実際の winit イベントは通らない。 IME 合成の
//! ような OS 依存の経路はここでは再現できない。

use std::cell::RefCell;

use sabitori_core::build::{BuildResult, CaretPos, TextMeasure, TextShape};
use sabitori_core::render_list::RenderCommand;
use sabitori_core::{Element, Rect, Size, TextMetrics, Typography};
use sabitori_input::{InputEvent, Key, Modifiers};
use sabitori_text::TextShaper;

use crate::declarative::{AppState, DeclarativeApp, UiCapture};

/// 決め打ちのテキスト計測。
///
/// 実フォントで測ると、 期待値がマシンにインストールされた書体に依存してしまう。
/// ここでは 1 文字 = `font_size * 0.5` 幅、 1 行 = `font_size` 高で固定する。
/// 折り返しは模していない。
pub struct StubMeasure;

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
        // **折り返しは模さないが、 `\n` は数える。**
        //
        // 数えないと `caret_pos` (論理行を数える) と食い違い、 「キャレットは
        // 8 行目にあるのに箱は 1 行ぶんの高さ」という、 現実には起こり得ない
        // 状態でテストが回ってしまう。 実際それでスクロール追従のテストが
        // 通らなかった。
        let lines = content.split('\n');
        let widest = lines.clone().map(|l| l.chars().count()).max().unwrap_or(0);
        let count = content.split('\n').count().max(1);
        TextMetrics {
            size: Size {
                width: widest as f32 * font_size * 0.5,
                height: count as f32 * font_size,
            },
            baseline: font_size * 0.8,
        }
    }

    fn caret_pos(&self, content: &str, byte_offset: usize, shape: TextShape<'_>) -> CaretPos {
        let (line, before) = stub_line_of(content, byte_offset);
        CaretPos {
            x: before.chars().count() as f32 * shape.font_size * 0.5,
            y: line as f32 * shape.font_size,
            line_height: shape.font_size,
            line,
        }
    }

    fn offset_at(&self, content: &str, point: (f32, f32), shape: TextShape<'_>) -> usize {
        let (x, y) = point;
        let target = ((y / shape.font_size).floor().max(0.0)) as usize;
        let mut acc = 0usize;
        for (i, line) in content.split('\n').enumerate() {
            if i == target {
                let cols = (x / (shape.font_size * 0.5)).round().max(0.0) as usize;
                let take: usize = line.chars().take(cols).map(char::len_utf8).sum();
                return acc + take;
            }
            acc += line.len() + 1;
        }
        content.len()
    }

    fn range_rects(
        &self,
        content: &str,
        range: (usize, usize),
        shape: TextShape<'_>,
    ) -> Vec<sabitori_core::Rect> {
        let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
        let cw = shape.font_size * 0.5;
        let mut out = Vec::new();
        let mut acc = 0usize;
        for (i, line) in content.split('\n').enumerate() {
            let (ls, le) = (acc, acc + line.len());
            if hi > ls && lo < le.max(ls) {
                let a = lo.clamp(ls, le) - ls;
                let b = hi.clamp(ls, le) - ls;
                let x0 = line[..a].chars().count() as f32 * cw;
                let x1 = line[..b].chars().count() as f32 * cw;
                if x1 > x0 {
                    out.push(sabitori_core::Rect::new(
                        x0,
                        i as f32 * shape.font_size,
                        x1 - x0,
                        shape.font_size,
                    ));
                }
            }
            acc = le + 1;
        }
        out
    }
}

/// 実物の cosmic-text で測る [`TextMeasure`] ([#91])。
///
/// 画面の描画が測るのと同じ [`TextShaper::measure_text`] を通すので、 折り返す
/// 位置も行数も実機と揃う。 GPU は要らない。 [`Harness::with_real_text`] が
/// 使うほか、 [`layout`] の代わりに `build_tree_measured` へ直接渡してもよい。
///
/// [#91]: https://github.com/Mutafika/sabitori/issues/91
pub struct ShaperMeasure {
    shaper: RefCell<TextShaper>,
}

impl ShaperMeasure {
    /// システムの書体 (と、 有効なら同梱の書体) で測る。 画面と同じ既定。
    pub fn new() -> Self {
        Self { shaper: RefCell::new(TextShaper::new()) }
    }

    /// アプリの書体の指定 ([`DeclarativeApp::fonts`] /
    /// `preferred_font_family` / `preferred_monospace_family`) を画面と同じく
    /// 当てたもの。
    pub fn for_app<A: DeclarativeApp>(app: &A) -> Self {
        let mut shaper = TextShaper::new();
        let fonts = crate::fonts::startup_fonts(app);
        if !fonts.is_empty() {
            shaper.prefer_user_fonts(&fonts);
        }
        shaper.set_preferred_family(app.preferred_font_family());
        shaper.set_preferred_monospace_family(app.preferred_monospace_family());
        Self { shaper: RefCell::new(shaper) }
    }
}

impl Default for ShaperMeasure {
    fn default() -> Self {
        Self::new()
    }
}

impl TextMeasure for ShaperMeasure {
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
    ) -> TextMetrics {
        self.shaper.borrow_mut().measure_text(
            content, font_size, bold, monospace, font_family, max_width, max_lines, typo,
        )
    }

    fn caret_pos(&self, content: &str, byte_offset: usize, shape: TextShape<'_>) -> CaretPos {
        self.shaper.borrow_mut().caret_pos(content, byte_offset, shape)
    }

    fn offset_at(&self, content: &str, point: (f32, f32), shape: TextShape<'_>) -> usize {
        self.shaper.borrow_mut().offset_at(content, point, shape)
    }

    fn range_rects(&self, content: &str, range: (usize, usize), shape: TextShape<'_>) -> Vec<Rect> {
        self.shaper.borrow_mut().range_rects(content, range, shape)
    }
}

/// `byte_offset` が何番目の論理行の、 行頭から何文字目かを返す。
///
/// **スタブは折り返しを模さない。** `measure` が `max_width` を見ていないので、
/// ここだけ折り返すと「測った高さ」と「キャレットの y」が食い違う。 `\n` で
/// 分かれた論理行だけ数え、 内部で辻褄を合わせておく。 実際の折り返しの検証は
/// `sabitori-text` 側で本物の shaper に対してやること。
fn stub_line_of(content: &str, byte_offset: usize) -> (usize, &str) {
    let n = byte_offset.min(content.len());
    let mut acc = 0usize;
    for (i, line) in content.split('\n').enumerate() {
        let end = acc + line.len();
        if n <= end {
            let mut cut = n - acc;
            while cut > 0 && !line.is_char_boundary(cut) {
                cut -= 1;
            }
            return (i, &line[..cut]);
        }
        acc = end + 1;
    }
    (0, "")
}

/// [`DeclarativeApp`] をヘッドレスで駆動する。
///
/// 窓も wgpu デバイスも作らない。 モジュールの doc も参照。
pub struct Harness<A: DeclarativeApp> {
    /// クレート内のテストからランタイムの内部状態を直接見るために開けてある
    /// (`declarative.rs` の `draw_gate_tests` 等)。 公開 API ではない。
    pub(crate) state: AppState<A>,
    width: f32,
    height: f32,
    /// `None` ならスタブ。 [`Self::with_real_text`] で実物の計測になる。
    real_text: Option<ShaperMeasure>,
    /// [`Self::mistakes`] のうち、 もう stderr に出した数。
    mistakes_shown: usize,
}

impl<A: DeclarativeApp> Harness<A> {
    /// ビューポートサイズを決めてアプリを載せる。 まだフレームは回らない。
    pub fn new(app: A, width: f32, height: f32) -> Self {
        Self {
            state: AppState::new(app),
            width,
            height,
            real_text: None,
            mistakes_shown: 0,
        }
    }

    /// [`Self::new`] と同じだが、 文字を**実物の cosmic-text で測る** ([#91])。
    ///
    /// スタブは折り返さないので、 `min_w(Px(0.0))` の付け忘れで文字が枠から
    /// はみ出す、 のような崩れを止められない。 こちらは画面と同じ所で折り返し、
    /// 行数に応じて箱の高さも変わる。 寸法は入っている書体で変わるので、 px の
    /// 値ではなく関係を assert すること (モジュールの doc を参照)。
    ///
    /// [#91]: https://github.com/Mutafika/sabitori/issues/91
    pub fn with_real_text(app: A, width: f32, height: f32) -> Self {
        let measure = ShaperMeasure::for_app(&app);
        Self {
            real_text: Some(measure),
            ..Self::new(app, width, height)
        }
    }

    /// 時間を `dt` 秒進める。
    ///
    /// アプリの `tick` と、 ランタイムのアニメーション (スクロールのばね・慣性、
    /// tooltip の遅延、 style / presence) が進む。 実装はランタイムと同じ
    /// `AppState::advance` を通るので、 tick 対象が増えても勝手に付いてくる。
    ///
    /// **ばねを使う挙動はこれを呼ばないと動かない。** 代表例が
    /// `scroll_intents()` — あれは `smooth_scroll_to` で目標を置くだけなので、
    /// 時間を進めないと位置は 1px も変わらない。
    ///
    /// ```ignore
    /// h.app_mut().pending_scroll = Some(0.0);
    /// h.frame();          // intent がランタイムへ渡る
    /// h.settle();         // ばねが目標に着くまで進める
    /// assert_eq!(h.scroll_y("list"), Some(0.0));
    /// ```
    pub fn tick(&mut self, dt: f32) {
        self.state.advance(dt);
    }

    /// アニメーションが落ち着くまでフレームを回す。
    ///
    /// 1 フレーム 16ms 換算で最大 `max_frames` 回。 ばねは漸近するので
    /// 「完全静止」は待たず、 実用上ふつうの上限で打ち切る。 何フレーム
    /// 回ったかを返す。
    pub fn settle_for(&mut self, max_frames: usize) -> usize {
        for i in 0..max_frames {
            self.tick(0.016);
            self.frame();
            if !self.state.is_animating() {
                return i + 1;
            }
        }
        max_frames
    }

    /// [`Self::settle_for`] を既定の上限 (120 フレーム ≒ 2 秒) で回す。
    pub fn settle(&mut self) -> usize {
        self.settle_for(120)
    }

    /// `ctx.safe_area` を決める（iOS のセーフエリアを模す）。次の [`Self::frame`] から効く。
    ///
    /// ヘッドレスには窓が無いので既定は 0。上下の余白を機種ごとに正しく空けているかは
    /// これで試す（Dynamic Island 機の縦 = 上 62 / 下 34、横 = 左右 62 / 下 21 など）。
    pub fn set_safe_area(&mut self, top: f32, right: f32, bottom: f32, left: f32) {
        self.state.safe_area_override = Some(sabitori_core::Edges::new(top, right, bottom, left));
    }

    /// ビューポートサイズを変える。 次の [`Self::frame`] から効く。
    pub fn resize(&mut self, width: f32, height: f32) {
        self.width = width;
        self.height = height;
    }

    /// 1 フレーム回す。
    ///
    /// ツリーを組み、 レイアウトし、 描画された結果としてコミットするところまで。
    /// クリックやキー入力は**直前のフレームの hit_regions**を見るので、 操作の前に
    /// 最低 1 回呼ぶこと。
    pub fn frame(&mut self) -> &BuildResult {
        let measure: &dyn TextMeasure = match &self.real_text {
            Some(real) => real,
            None => &StubMeasure,
        };
        let mut frame = self.state.build_frame(self.width, self.height, measure);
        // ★**overlay も畳んでからコミットする。**実機の描画路は
        // `absorb_overlay` を通すのに、ここだけ `build_result` をそのまま
        // 渡していたので、`overlay_view` が返した menu は Harness から
        // **見えなかった** — 当たり領域も描画命令も落ちるので、消費側は
        // 「menu の行が押せるか」を試しに書けず、木を自分で組み直していた。
        crate::runtime_shared::absorb_overlay(&mut frame.build_result, frame.overlay_build);
        self.state.commit_build(frame.build_result);
        // テストはふつうログの出し先を持たない。 stderr なら `cargo test` が溜めておき、
        // **落ちたテストのぶんだけ**見せるので、「押したのに変わらない」の隣に理由が出る。
        for mistake in &self.state.mistakes()[self.mistakes_shown..] {
            eprintln!("sabitori: {mistake}");
        }
        self.mistakes_shown = self.state.mistakes().len();
        self.build()
    }

    /// 直近のフレームのビルド結果。 [`Self::frame`] を 1 度も呼んでいなければ panic。
    pub fn build(&self) -> &BuildResult {
        self.state
            .last_build
            .as_ref()
            .expect("frame() を先に呼ぶこと — ヒット領域が無いと操作を流せない")
    }

    /// 直近のフレームで**親からはみ出した子** ([#95](https://github.com/Mutafika/sabitori/issues/95))。
    ///
    /// 「この幅で崩れない」を全画面の回帰テストにする口。幅を変えて
    /// [`Self::resize`] → [`Self::settle`] し、空であることを確かめる。文字のはみ出しまで
    /// 見るなら [`Self::with_real_text`] で組む (スタブの計測は折り返さない)。
    /// 何が対象外かは [`sabitori_core::build::LayoutOverflow`] を参照。
    pub fn overflows(&self) -> &[sabitori_core::build::LayoutOverflow] {
        &self.build().overflows
    }

    /// **コンパイルは通るのに何も起きない書き間違い**。 空なら無い。
    ///
    /// - `.click(ctx, id, |x: &mut X| ..)` の `X` がアプリの型と違う — 押しても何も起きない
    /// - 同じ id の要素が 2 つある — どれを押しても後に書いた方の処理が鳴る
    /// - id の無い要素に、id で見分ける物 (`.hover` / `.focusable` / `.droppable` など) を
    ///   書いた。id の無い `button()` も押せない
    ///
    /// 押さなくても、 [`Self::frame`] で画面に出た時点で載る。 それまでに回した全フレームの
    /// ぶんが溜まるので、 ひととおり操作した最後に 1 回見ればよい:
    ///
    /// ```ignore
    /// assert!(h.mistakes().is_empty(), "{:#?}", h.mistakes());
    /// ```
    ///
    /// 見つけるのは debug ビルドだけ (`cargo test --release` ではいつも空)。
    pub fn mistakes(&self) -> &[String] {
        self.state.mistakes()
    }

    /// アプリへの不変参照。 assert はここから。
    pub fn app(&self) -> &A {
        &self.state.app
    }

    /// アプリへの可変参照。 テストの前提を直に組み立てたいとき用。
    pub fn app_mut(&mut self) -> &mut A {
        &mut self.state.app
    }

    /// アプリが [`DeclarativeApp::take_new_windows`] で頼んだ主窓を、 それぞれ
    /// 同じ大きさ・同じ字の測り方の `Harness` にして受け取る。 本物のランタイムが
    /// 窓を作るのと同じく、 頼まれた分はここで空になる。
    ///
    /// 窓ごとに入力も描画も別なので、 開いた窓は返った `Harness` で操作する。
    pub fn take_new_windows(&mut self) -> Vec<Harness<A>> {
        let (width, height) = (self.width, self.height);
        let real_text = self.real_text.is_some();
        self.state
            .app
            .take_new_windows()
            .into_iter()
            .map(|app| {
                if real_text {
                    Harness::with_real_text(app, width, height)
                } else {
                    Harness::new(app, width, height)
                }
            })
            .collect()
    }

    /// ランタイムがアプリへ最後に渡した [`UiCapture`]。
    ///
    /// 中身は「ポインタ / キーボードを UI が掴んでいるか」の 2 つだけ。
    /// **フォーカス中の id はここには載っていない** ので [`Self::focused_id`] を使う。
    pub fn capture(&self) -> &UiCapture {
        &self.state.last_capture
    }

    /// いまフォーカスを持っている要素の id。
    ///
    /// `UiCapture` からは引けないので直に出す (issue #19 の使用感確認で判明)。
    /// アプリ側からは `ViewContext::focused` で同じ値が見える。
    pub fn focused_id(&self) -> Option<&str> {
        self.state.focused_id.as_deref()
    }

    /// いまポインタの下にある要素の id。
    ///
    /// `focused_id` と同じ立場で、`UiCapture` からは引けないので直に出す。
    /// アプリ側からは `ViewContext::hovered` で同じ値が見える。
    ///
    /// 「ホバーしても光らない」は 2 つに分かれる — **塗りが弱い**のか、
    /// **追跡が死んでいる**のか。これはその 2 つを分けるための口
    /// ([#49](https://github.com/Mutafika/sabitori/issues/49))。
    /// アプリが `view()` の中で `ctx.hovered` を控えに書き写して読む手もあるが、
    /// それでは確かめているのがランタイムの状態ではなくアプリの控えになる。
    pub fn hovered_id(&self) -> Option<&str> {
        self.state.hovered_id.as_deref()
    }

    /// いま運んでいる物 — `(payload, 掴んだ要素の id)`。運んでいなければ `None`。
    ///
    /// `press_at` だけでは `None` のまま。`DragManager` は 5px の閾値を越えて
    /// 初めて `Pending` から `Active` に上がるので、`move_to` で動かす必要がある
    /// ([#48](https://github.com/Mutafika/sabitori/issues/48))。
    ///
    /// アプリ側から見た `ViewContext::drag` と違い、こちらは `over_drop_zone` を
    /// 含まない — あれはフレームを組むときに hit_regions から引かれるので、
    /// `frame()` を回した後の `ViewContext` で見ること。
    pub fn drag_info(&self) -> Option<(String, Option<String>)> {
        self.state.drag_manager.drag_info()
    }

    /// いま何かを運んでいるか。
    pub fn dragging(&self) -> bool {
        self.state.drag_manager.is_active()
    }

    /// 座標を指定してポインタを動かす。
    ///
    /// 実機の `CursorMoved` と同じ 1 本 (`pointer_moved_to`) を通るので、
    /// ホバーの更新だけでなく `on_pointer_move` / `on_input(PointerMoved)` /
    /// ドラッグの前進 / テキスト選択の伸長まで、実機と同じことが起きる。
    ///
    /// かつてはホバーの更新しかしておらず、`DragManager` を前に進めていなかった。
    /// 5px の閾値を越えられないので、Harness からはドラッグが永遠に成立せず、
    /// `press_at` → `move_to` → `release` と書いても「押しっぱなしで動かしただけ」
    /// になっていた ([#48](https://github.com/Mutafika/sabitori/issues/48))。
    pub fn move_to(&mut self, x: f32, y: f32) {
        self.state.pointer_moved_to(x, y);
    }

    /// 座標を指定して主ボタンを押して離す。
    pub fn click_at(&mut self, x: f32, y: f32) {
        self.move_to(x, y);
        self.state.press_primary();
        self.state.release_primary();
    }

    /// 指で `(x, y)` をタップする (触れて、動かさずに離す)。iPad などの指の道を通る —
    /// クリックは離したときに鳴り、テキスト欄なら触れた所にキャレットが来る。
    pub fn tap_at(&mut self, x: f32, y: f32) {
        self.state.handle_touch(winit::event::TouchPhase::Started, 0, x, y);
        self.state.handle_touch(winit::event::TouchPhase::Ended, 0, x, y);
    }

    /// 押したままにする（ドラッグの起点）。
    pub fn press_at(&mut self, x: f32, y: f32) {
        self.move_to(x, y);
        self.state.press_primary();
    }

    /// 押していたボタンを離す。
    pub fn release(&mut self) {
        self.state.release_primary();
    }

    /// 外 (Finder など) からファイルを持ってきて `(x, y)` の上に置く (まだ落とさない)。
    ///
    /// 実機と同じく `on_file_hover` が 1 ファイルずつ届き、ドラッグの間は `ctx.drag` に
    /// [`FILE_DRAG`](sabitori_core::FILE_DRAG) として出る (`over_drop_zone` は `(x, y)` の下の
    /// `.droppable()`)。実機は OS にカーソルを聞くが、Harness には窓が無いので渡した位置を使う。
    /// 見た目を確かめるなら続けて [`Self::frame`]。
    pub fn hover_files(&mut self, paths: &[std::path::PathBuf], x: f32, y: f32) {
        for p in paths {
            self.state.file_hovered(p.clone());
        }
        if let Some(d) = self.state.file_drag.as_mut() {
            d.pos = Some((x, y));
        }
    }

    /// 持ってきているファイルを `(x, y)` へ動かす (落とさない)。
    pub fn move_file_hover(&mut self, x: f32, y: f32) {
        if let Some(d) = self.state.file_drag.as_mut() {
            d.pos = Some((x, y));
        }
    }

    /// 外から持ってきたファイルを `(x, y)` で落とす。
    ///
    /// 実機と同じく 1 ファイルずつ届け、周回の終わりにまとめて 1 回で
    /// `on_file_drop_at(paths, 落とした所の drop zone)` を呼ぶ。
    pub fn drop_files(&mut self, paths: &[std::path::PathBuf], x: f32, y: f32) {
        for p in paths {
            self.state.file_dropped(p.clone());
        }
        if let Some(d) = self.state.file_drag.as_mut() {
            d.pos = Some((x, y));
        }
        self.state.flush_file_drop();
    }

    /// 外から持ってきたファイルを、落とさずに窓の外へ出す。
    pub fn cancel_file_hover(&mut self) {
        self.state.file_hover_cancelled();
    }

    /// 窓のつかみどころ (`.window_drag()`) を押して頼まれた窓の操作を取り出す。
    /// 本物の窓ではランタイムがその場で窓へ渡すが、Harness には窓が無いので
    /// ここに残る。取り出すと空になる。
    pub fn take_window_gesture(&mut self) -> Option<crate::WindowGesture> {
        self.state.window_gesture.take()
    }

    /// 利用者が閉じようとしたのと同じく、[`DeclarativeApp::on_close_requested`] を通す
    /// (窓の閉じるボタンなら [`CloseReason::Window`]、⌘Q なら [`CloseReason::Quit`])。
    /// アプリが断らなければ閉じた扱いになり、`true` を返す。
    ///
    /// [`CloseReason::Window`]: crate::CloseReason::Window
    /// [`CloseReason::Quit`]: crate::CloseReason::Quit
    pub fn request_close(&mut self, reason: crate::CloseReason) -> bool {
        self.state.request_close(reason)
    }

    /// 窓の操作ボタン (`.window_action(..)`) を押して頼まれたことを取り出す。本物の窓
    /// ではランタイムがその場で窓に掛けるが、Harness には窓が無いのでここに残る
    /// (閉じるだけは本物と同じく窓を閉じる側にも回る)。取り出すと空になる。
    pub fn take_window_action(&mut self) -> Option<sabitori_core::WindowAction> {
        self.state.window_action.take()
    }

    /// `ctx.window_state` (フルスクリーンか・拡大しているか) をこの値にする。
    /// 次の [`Self::frame`] から効く。Harness には窓が無いので、既定は全部 `false`。
    pub fn set_window_state(&mut self, state: sabitori_core::WindowState) {
        self.state.window_state_override = Some(state);
    }

    /// 右ボタンを座標で押して離す。 `on_input` に
    /// `PointerPressed` / `PointerReleased { button: Some(Right) }` が届き、
    /// 押下が消費されなければ `on_right_click(id, x, y)` が鳴る (空白なら `""`)。
    pub fn right_click_at(&mut self, x: f32, y: f32) {
        self.move_to(x, y);
        self.state.press_secondary();
        self.state.release_secondary();
    }

    /// `id` の要素の中心を右クリックする。 見えていなければ panic
    /// ([`Self::click`] と同じ)。
    pub fn right_click(&mut self, id: &str) {
        let (x, y) = self.center_of(id);
        self.right_click_at(x, y);
    }

    /// 同じ座標を続けて 2 回クリックする。 回数は実時計で数えるので、 2 打目の
    /// `PointerPressed::click_count` は 2、 同じ対象なら `on_double_click` が鳴る。
    pub fn double_click_at(&mut self, x: f32, y: f32) {
        self.click_at(x, y);
        self.click_at(x, y);
    }

    /// `id` の要素の中心をダブルクリックする。
    pub fn double_click(&mut self, id: &str) {
        let (x, y) = self.center_of(id);
        self.double_click_at(x, y);
    }

    /// ホイール 1 イベントを座標へ送る。 経路は実ランタイムと同じ:
    /// `on_input(InputEvent::Wheel)` → その向きに動ける管理コンテナ →
    /// `on_scroll` / `on_scroll_xy`。 符号は winit と同じで、 **負の `dy` が
    /// 下へスクロール** ([`Self::scroll`] とは逆なので注意)。
    ///
    /// 精密入力 (`precise = true`)、 位相は `Moved` として送る。 ばねは整定
    /// させないので、 位置を読むなら [`Self::settle`] を挟む。
    pub fn wheel_at(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        self.wheel_phase_at(x, y, dx, dy, sabitori_input::WheelPhase::Moved);
    }

    /// 位相つきのホイール。 トラックパッドの 1 ジェスチャ
    /// (`Started` → `Moved`… → `Ended`) を再現するときに使う。 精密入力として送る。
    pub fn wheel_phase_at(
        &mut self,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        phase: sabitori_input::WheelPhase,
    ) {
        self.move_to(x, y);
        self.state.wheel(dx, dy, true, phase);
    }

    /// 刻みホイール (`precise = false`) を 1 ノッチぶん送る。 `lines` は行数で、
    /// ランタイムが [`sabitori_input::LINE_DELTA_PX`] 倍して px に直す。
    pub fn wheel_lines_at(&mut self, x: f32, y: f32, lines_x: f32, lines_y: f32) {
        self.move_to(x, y);
        let k = sabitori_input::LINE_DELTA_PX;
        self.state
            .wheel(lines_x * k, lines_y * k, false, sabitori_input::WheelPhase::Moved);
    }

    /// `id` の要素の中心をクリックする。
    ///
    /// 直近のフレームの hit_regions から引く。 **見えていない要素は引けない** —
    /// クリップで外れた要素は hit_regions に載らないため。 その場合は
    /// [`Self::rect_of`] が `None` を返し、 ここは panic する。
    pub fn click(&mut self, id: &str) {
        let (x, y) = self.center_of(id);
        self.click_at(x, y);
    }

    /// `id` の要素の矩形。 見えていなければ `None`。
    pub fn rect_of(&self, id: &str) -> Option<sabitori_core::Rect> {
        self.build()
            .hit_regions
            .iter()
            .find(|r| r.id.as_deref() == Some(id))
            .map(|r| r.rect)
    }

    /// `needle` を含む文字の**描かれる箱** (最初に見つかったもの)。
    ///
    /// 文字には id を付けないことが多く、 [`Self::rect_of`] では引けない。
    /// 箱は文字の要素のレイアウト結果 (padding の内側) で、 折り返した行数ぶんの
    /// 高さがある。 枠からのはみ出しを見るのに使う。 overlay の文字も探す。
    pub fn text_rect(&self, needle: &str) -> Option<Rect> {
        let build = self.build();
        build
            .all_commands()
            .find_map(|c| match c {
                RenderCommand::Text(t) if t.content.contains(needle) => Some(Rect::new(
                    t.position.x,
                    t.position.y,
                    t.max_width,
                    t.max_height,
                )),
                _ => None,
            })
    }

    fn center_of(&self, id: &str) -> (f32, f32) {
        let rect = self.rect_of(id).unwrap_or_else(|| {
            let ids: Vec<&str> = self
                .build()
                .hit_regions
                .iter()
                .filter_map(|r| r.id.as_deref())
                .collect();
            panic!("id {id:?} が見当たらない。 このフレームに居るのは {ids:?}")
        });
        (
            rect.origin.x + rect.size.width * 0.5,
            rect.origin.y + rect.size.height * 0.5,
        )
    }

    /// **描かれる文字列** — 行数の上限で切られたなら「…」を付けた後の形
    /// ([#110](https://github.com/Mutafika/sabitori/issues/110))。`needle` を含む
    /// 最初の文字を探す。
    ///
    /// 横並びの文字は既定で 1 行の「…」になる (#109) ので、「どこで切れたか」を
    /// 回帰テストで止めるのに使う。切り方は画面と同じ関数を通る。**実物の計測
    /// ([`Self::with_real_text`]) のときだけ**意味があり、スタブでは切らずにそのまま返す。
    pub fn drawn_text(&self, needle: &str) -> Option<String> {
        let build = self.build();
        let t = build
            .all_commands()
            .find_map(|c| match c {
                RenderCommand::Text(t) if t.content.contains(needle) => Some(t),
                _ => None,
            })?;
        let Some(real) = &self.real_text else { return Some(t.content.to_string()) };
        let max_width = (t.max_width > 0.0 && t.max_width < f32::MAX).then_some(t.max_width);
        Some(real.shaper.borrow_mut().clamped_text(
            &t.content,
            t.font_size,
            t.bold,
            t.monospace,
            t.font_family.as_deref(),
            max_width,
            t.max_lines,
            t.typo,
        ))
    }

    /// キーを押して離す。 押しっぱなしを作りたいなら [`Self::key_down`]。
    pub fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.key_down(key, modifiers);
        self.key_up(key, modifiers);
    }

    /// 文字の出る鍵を押して離す。実機と同じく、押下と**その押下で出る文字**
    /// (`text`) が 1 つの出来事で届く — [`Self::key`] のあとに [`Self::text`] を
    /// 呼ぶのとは違い、押下を受けた部品が同じ押下の文字をどう扱うかまで確かめられる。
    pub fn key_with_text(&mut self, key: Key, modifiers: Modifiers, text: &str) {
        self.state.set_modifiers(modifiers);
        self.state.handle_key_input(key, true, text.chars().collect());
        self.state.handle_key_input(key, false, Vec::new());
    }

    /// キー押下。 `modifiers` はこの時点の状態としてランタイムに入る。
    pub fn key_down(&mut self, key: Key, modifiers: Modifiers) {
        self.state.set_modifiers(modifiers);
        self.state.handle_key_input(key, true, Vec::new());
    }

    /// キー解放。
    pub fn key_up(&mut self, key: Key, modifiers: Modifiers) {
        self.state.set_modifiers(modifiers);
        self.state.handle_key_input(key, false, Vec::new());
    }

    /// 修飾キーの状態を変える（`ModifiersChanged` が飛ぶ）。
    pub fn set_modifiers(&mut self, modifiers: Modifiers) {
        self.state.set_modifiers(modifiers);
    }

    /// 文字を打つ。 IME を経由しない直接入力（`CharInput`）として届く。
    ///
    /// 日本語変換の合成は OS の IME が作るものなので、 ここでは再現できない。
    /// 変換中の挙動をテストしたいなら `TextInputState::on_ime_preedit` を直に叩くこと。
    pub fn text(&mut self, s: &str) {
        for ch in s.chars() {
            self.state
                .handle_key_input(Key::Other, true, vec![ch]);
        }
    }

    /// **打鍵が行き場を失ったテキスト欄**の id。 空なら配線は通っている。
    ///
    /// `text_input(..)` を `view()` に置いただけでは文字は入らない。
    /// [`DeclarativeApp::on_focused_input`](crate::DeclarativeApp::on_focused_input)
    /// を実装して欄の状態へ繋ぐ必要がある。 忘れると **フォーカスは入って枠も
    /// 光るのに、 打った文字がどこにも行かない** — コンパイルは通り、 パニックも
    /// せず、 ただ何も起きない。
    ///
    /// ランタイムは実行時に一度 `log::warn!` を出すが、 ログは見落とす。
    /// テストから直接見られるようにしてある:
    ///
    /// ```ignore
    /// h.click("name");
    /// h.text("a");
    /// assert!(h.unrouted_text_inputs().is_empty(), "配線漏れ: {:?}", h.unrouted_text_inputs());
    /// ```
    pub fn unrouted_text_inputs(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = self
            .state
            .unrouted_text_inputs()
            .iter()
            .map(|s| s.as_str())
            .collect();
        ids.sort_unstable();
        ids
    }

    /// IME の変換中テキストを流す (日本語変換の途中)。
    ///
    /// `cursor` は `text` 内のバイト範囲で、 IME が「いまここを編集中」と伝えて
    /// くるもの。 `None` なら末尾。 この時点では**確定していない** — 表示には
    /// 出るが、 欄の本文 (`text()`) には入らない。
    ///
    /// ```ignore
    /// h.click("name");
    /// h.text("a");
    /// h.ime_preedit("にほん", None);
    /// assert_eq!(h.app().name.text(), "a");                       // 未確定
    /// assert_eq!(h.app().name.display_text_with_preedit(), "aにほん"); // 見えている
    /// h.ime_commit("日本");
    /// assert_eq!(h.app().name.text(), "a日本");
    /// ```
    pub fn ime_preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        self.dispatch_focused(InputEvent::ImePreedit { text: text.to_string(), cursor });
    }

    /// IME の確定 (変換を決定した)。 変換中の文字列が本文に入る。
    pub fn ime_commit(&mut self, text: &str) {
        self.dispatch_focused(InputEvent::ImeCommit { text: text.to_string() });
    }

    /// IME が有効になったことにする。
    pub fn ime_enabled(&mut self) {
        self.dispatch_focused(InputEvent::ImeEnabled);
    }

    /// フォーカス経路 → アプリ の順で 1 イベント配る。 ランタイム本体と同じ順序。
    fn dispatch_focused(&mut self, event: InputEvent) {
        if !self.state.route_to_managed(&event) {
            let handled = match self.state.focused_id.clone() {
                Some(id) => self.state.app.on_focused_input(&id, &event),
                None => false,
            };
            if !handled {
                self.state.app.on_input(&event);
            }
        }
    }

    /// ペーストされたことにする。 実際のクリップボードには触れない。
    ///
    /// ランタイムの Cmd/Ctrl+V ハンドラは
    /// 「ショートカット判定 → `clipboard::read_text()` → `Paste` を配信」 の 3 段。
    /// ここは最後の配信だけを再現する。 実クリップボードを読む部分は環境依存なので
    /// テストからは外してある (判定部分は `clipboard` モジュールのテストが見ている)。
    pub fn paste(&mut self, text: &str) {
        self.dispatch_focused(InputEvent::Paste { text: text.to_string() });
    }

    /// 管理スクロールコンテナ（`.scroll(id)`）を動かす。 `dy` は logical px、
    /// 正が下方向。 バネの整定を待たずに値を確定させる。
    ///
    /// `id` が管理対象でなければ（`.scroll_manual` や存在しない id）何もしない。
    pub fn scroll(&mut self, id: &str, dy: f32) {
        if let Some(sv) = self.state.scroll_states.get_mut(id) {
            sv.on_scroll_xy(0.0, -dy);
            for _ in 0..240 {
                sv.tick(1.0 / 60.0);
            }
        }
    }

    /// **保留中の非同期タスクが全部終わるまで待ち、結果を反映してから 1 フレーム
    /// 組む** ([#64])。
    ///
    /// これが無かったので、アプリは `#[cfg(test)]` で `pump()` のような口を
    /// 自分に生やしていた。テストのためだけの入口が本体に残る形。
    ///
    /// タスクが 5 秒で終わらなければ panic する — 「待ち続けて固まるテスト」は
    /// 落ちるテストより厄介なので。
    ///
    /// [#64]: https://github.com/Mutafika/sabitori/issues/64
    pub fn run_until_idle(&mut self) -> &BuildResult {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            // 1 フレーム組むと、届いている結果がアプリに当たる
            // (`build_frame` が汲む)。当たった処理が次のタスクを投げたら
            // (結果を受けて読み直す、など)、それも待つ。
            self.frame();
            // `pending() == 0` ではなく `is_idle()`。結果は「届いた (pending が
            // 減った)」のに「まだ当てていない (次の drain 待ち)」状態を取れるので、
            // 数だけ見て止まると、その 1 つを取り残したまま戻っていた。
            let idle = self.state.app.tasks().map(|t| t.is_idle()).unwrap_or(true);
            if idle {
                break;
            }
            let pending = self.state.app.tasks().map(|t| t.pending()).unwrap_or(0);
            assert!(
                std::time::Instant::now() < deadline,
                "非同期タスクが 5 秒で終わらない (残り {pending} 件)"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        // 最後の結果を当てたフレームをもう 1 枚。
        self.frame()
    }

    /// `id` が見えるまでスクロールする ([#75] の 8)。
    ///
    /// 画面外の保存ボタンを押すテストで、「見えるまで少しずつスクロールする
    /// 関数」をアプリ側のテストに書かせないための口。`container` は
    /// `.scroll(id)` を書いたコンテナの id。
    ///
    /// 見つからない / 届かないときは `false`。
    ///
    /// [#75]: https://github.com/Mutafika/sabitori/issues/75
    pub fn scroll_into_view(&mut self, container: &str, id: &str) -> bool {
        // 画面に出ていれば終わり。`hit_regions` は見えているものしか持たない
        // ので、`rect_of` が返る = 見えている。
        for _ in 0..200 {
            if self.rect_of(id).is_some() {
                return true;
            }
            let before = self.scroll_y(container);
            self.scroll(container, 40.0);
            self.frame();
            // これ以上動かないなら、そこに無い。
            if self.scroll_y(container) == before {
                return self.rect_of(id).is_some();
            }
        }
        self.rect_of(id).is_some()
    }

    /// 横に `dx` だけスクロールする (`scroll` の横版)。
    ///
    /// ホイールの経路 (`wheel_at`) と違って**その場で位置を動かす**ので、
    /// 座標も符号の向きも気にせずに書ける。ガント表や横に長い表の
    /// 「左端へ戻す」を確かめるのに使う ([#74])。
    ///
    /// [#74]: https://github.com/Mutafika/sabitori/issues/74
    pub fn scroll_x(&mut self, id: &str, dx: f32) {
        if let Some(sv) = self.state.scroll_states.get_mut(id) {
            sv.on_scroll_xy(-dx, 0.0);
            for _ in 0..240 {
                sv.tick(1.0 / 60.0);
            }
        }
    }

    /// 管理スクロールコンテナの現在位置。 管理対象でなければ `None`。
    pub fn scroll_y(&self, id: &str) -> Option<f32> {
        self.state.scroll_states.get(id).map(|sv| sv.scroll_y.value())
    }

    /// 管理スクロールコンテナの現在の横位置。
    pub fn scroll_x_of(&self, id: &str) -> Option<f32> {
        self.state.scroll_states.get(id).map(|sv| sv.scroll_x.value())
    }

    /// このフレームに居る id を並べる。 assert が落ちたときの手掛かり用。
    pub fn visible_ids(&self) -> Vec<String> {
        self.build()
            .hit_regions
            .iter()
            .filter_map(|r| r.id.clone())
            .collect()
    }
}

/// `Element` をレイアウトだけ通す。 ランタイムを組まずにツリーの寸法を見たいとき用。
///
/// 幅の区分ごとの上書き (`.at(..)`) は畳まない — 先に
/// [`sabitori_core::element::apply_size_rules`] を呼ぶこと。
pub fn layout(root: &Element, width: f32, height: f32) -> BuildResult {
    sabitori_core::build::build_tree_measured(root, width, height, &StubMeasure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sabitori_core::{div, Dimension::Px};

    #[derive(Default)]
    struct Counter {
        clicks: Vec<String>,
        keys: Vec<Key>,
    }

    impl DeclarativeApp for Counter {
        fn view(&self, _ctx: &sabitori_core::ViewContext) -> Element {
            div().flex_col().children([
                div().id("a").w(Px(100.0)).h(Px(40.0)),
                div().id("b").w(Px(100.0)).h(Px(40.0)),
            ])
        }
        fn on_click(&mut self, id: &str) {
            self.clicks.push(id.to_string());
        }
        fn on_input(&mut self, event: &sabitori_input::InputEvent) -> bool {
            if let sabitori_input::InputEvent::KeyInput { key, pressed: true, .. } = event {
                self.keys.push(*key);
            }
            false
        }
    }

    /// id を指定したクリックが、 その要素の `on_click` を撃つこと。
    #[test]
    fn click_by_id_reaches_the_app() {
        let mut h = Harness::new(Counter::default(), 400.0, 300.0);
        h.frame();
        h.click("b");
        assert_eq!(h.app().clicks, vec!["b".to_string()]);
    }

    /// 座標指定のクリックが、 その座標に居る要素に当たること。
    #[test]
    fn click_at_hits_the_element_under_the_point() {
        let mut h = Harness::new(Counter::default(), 400.0, 300.0);
        h.frame();
        let rect = h.rect_of("a").expect("a が見えていること");
        h.click_at(rect.origin.x + 1.0, rect.origin.y + 1.0);
        assert_eq!(h.app().clicks, vec!["a".to_string()]);
    }

    /// キー入力がアプリまで届くこと。
    #[test]
    fn key_reaches_the_app() {
        let mut h = Harness::new(Counter::default(), 400.0, 300.0);
        h.frame();
        h.key(Key::Enter, Modifiers::default());
        assert_eq!(h.app().keys, vec![Key::Enter]);
    }

    /// 居ない id を叩いたら、 何が居るのかを添えて落ちること。
    /// テストが落ちたときに原因を追えるかどうかは、 足場の使い勝手そのもの。
    #[test]
    #[should_panic(expected = "が見当たらない")]
    fn clicking_a_missing_id_says_what_is_there() {
        let mut h = Harness::new(Counter::default(), 400.0, 300.0);
        h.frame();
        h.click("nope");
    }
}

#[cfg(test)]
mod drag_and_hover_tests {
    //! Harness からドラッグを最後まで運べること ([#48]) と、ホバー追跡を
    //! 外から読めること ([#49])。
    //!
    //! **[#44] がテストの外に居座っていた区間がここ。** `move_to` が
    //! `DragManager` を前に進めていなかったので、`drag_ghost` を書いても
    //! テストから踏む手段が無く、実機で目視するまで壊れていることに気付けなかった。
    //!
    //! [#48]: https://github.com/Mutafika/sabitori/issues/48
    //! [#49]: https://github.com/Mutafika/sabitori/issues/49
    //! [#44]: https://github.com/Mutafika/sabitori/issues/44

    use super::*;
    use crate::ViewContext;
    use sabitori_core::element::*;

    #[derive(Default)]
    struct DragApp {
        /// `on_drop` が届いた記録: (運んだ物, 落とした先)。
        dropped: Vec<(String, String)>,
    }

    impl DeclarativeApp for DragApp {
        fn view(&self, _ctx: &ViewContext) -> Element {
            div().w(Px(400.0)).h(Px(200.0)).flex_row().children([
                div()
                    .id("card")
                    .w(Px(100.0))
                    .h(Px(100.0))
                    .bg(sabitori_core::Color::new(0.2, 0.4, 0.9, 1.0))
                    .draggable("card-1"),
                div()
                    .id("bin")
                    .w(Px(100.0))
                    .h(Px(100.0))
                    .bg(sabitori_core::Color::new(0.9, 0.2, 0.2, 1.0))
                    .droppable(),
            ])
        }

        fn drag_ghost(&self, _ctx: &ViewContext) -> Option<Element> {
            Some(div().w(Px(20.0)).h(Px(20.0)))
        }

        fn on_drop(&mut self, data: &str, target_id: &str) {
            self.dropped.push((data.into(), target_id.into()));
        }
    }

    fn harness() -> Harness<DragApp> {
        let mut h = Harness::new(DragApp::default(), 400.0, 200.0);
        h.frame();
        h
    }

    /// **報告された形そのもの。** press → move → release で `on_drop` が届く。
    #[test]
    fn a_drag_can_be_carried_all_the_way_to_a_drop() {
        let mut h = harness();
        h.press_at(50.0, 50.0);
        h.move_to(150.0, 50.0); // 閾値 5px を大きく越える
        h.frame();
        h.release();

        assert_eq!(
            h.app().dropped,
            vec![("card-1".to_string(), "bin".to_string())],
            "on_drop が届いていない"
        );
    }

    /// ドラッグ中はランタイムが運搬状態を持っている。
    #[test]
    fn the_drag_is_visible_while_carrying() {
        let mut h = harness();
        h.press_at(50.0, 50.0);
        h.move_to(150.0, 50.0);
        assert!(h.dragging(), "運んでいる最中なのに drag が立っていない");
        assert_eq!(
            h.drag_info().map(|(d, _)| d),
            Some("card-1".to_string()),
            "運んでいる物が取れない"
        );
    }

    /// **5px を越えないと始まらない。** 閾値の扱いは実機と同じ。
    #[test]
    fn a_press_without_movement_is_not_a_drag() {
        let mut h = harness();
        h.press_at(50.0, 50.0);
        h.move_to(52.0, 50.0); // 2px — 閾値未満
        assert!(!h.dragging(), "2px で drag が始まってしまった");
        h.release();
        assert!(h.app().dropped.is_empty(), "drop していないのに on_drop が来た");
    }

    /// drop zone の外で離したら、何も落ちない。
    #[test]
    fn releasing_outside_a_drop_zone_drops_nothing() {
        let mut h = harness();
        h.press_at(50.0, 50.0);
        h.move_to(50.0, 180.0); // どちらの箱でもない所
        h.frame();
        h.release();
        assert!(h.app().dropped.is_empty());
    }

    /// #49: ホバー追跡を外から読める。
    #[test]
    fn the_hovered_id_is_readable() {
        let mut h = harness();
        h.move_to(50.0, 50.0);
        assert_eq!(h.hovered_id(), Some("card"));
        h.move_to(150.0, 50.0);
        assert_eq!(h.hovered_id(), Some("bin"));
        h.move_to(50.0, 190.0);
        assert_eq!(h.hovered_id(), None, "どの要素の上でもない");
    }
}
