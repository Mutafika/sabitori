use sabitori_anim::{Animated, Spring};

/// Virtual scrolling container (2D).
///
/// Tracks both axes. Horizontal is a no-op when `content_width <= viewport_width`
/// (i.e., `max_scroll_x == 0`), which is the default after [`ScrollView::new`]
/// so existing vertical-only callers keep working unchanged.
pub struct ScrollView {
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub content_width: f32,
    pub content_height: f32,
    /// Current scroll offset along X (animated, spring-backed).
    pub scroll_x: Animated<f32>,
    /// Current scroll offset along Y (animated, spring-backed).
    pub scroll_y: Animated<f32>,
    /// Fling velocity in px/sec along each axis. Non-zero during inertia.
    velocity_x: f32,
    velocity_y: f32,
    /// 指の直前の動き `(dt, dx, dy)`。[`FLING_WINDOW`] 分だけ持つ。離した速さはここから。
    moves: std::collections::VecDeque<(f32, f32, f32)>,
    /// Whether the user is actively dragging (suppresses fling integration).
    pub scrolling: bool,
}

/// Fling deceleration rate. `velocity *= exp(-FLING_DECAY * dt)` each tick.
const FLING_DECAY: f32 = 4.0;
/// Below this |velocity| the fling is considered stopped (px/sec).
const FLING_EPSILON: f32 = 5.0;
/// Hard cap on captured drag velocity (px/sec). Prevents pathological
/// micro-samples from producing runaway flings.
const MAX_FLING_VELOCITY: f32 = 8000.0;
/// 離した速さを測る長さ (秒)。直前の 1 回だけで測ると、描画の間にたまってまとめて
/// 届いた動き (間隔がほぼ 0) で速さが跳ね、同じ弾き方でも滑る距離が毎回変わる。
/// 動きがこれより長く途切れたら、指は止まっていた (離しても滑らない)。
const FLING_WINDOW: f32 = 0.1;
/// 動き 1 回の間隔の下限 (秒)。動きは画面の書き換えごとに 1 回届く (速くて 120Hz) ので、
/// これより詰まって見えるのは、まとめて処理したから。
const MIN_MOVE_INTERVAL: f32 = 1.0 / 120.0;
/// Rubber-band coefficient. Higher = stiffer resistance.
/// iOS-style asymptote: `displayed = sign * (1 - 1/(k*|raw|/dim + 1)) * dim`.
const RUBBER_COEFF: f32 = 0.55;

/// Multiplier applied when a vertical wheel is redirected onto a horizontal
/// strip. The runtime's ~20px/notch step suits text lines but is tiny across a
/// wide carousel; boosting it makes a notch travel roughly one item.
const H_WHEEL_BOOST: f32 = 5.0;

/// Asymptotic rubber-band: maps an unbounded overscroll offset to a
/// bounded displayed offset (approaches `dim` but never reaches it).
/// `offset` is the raw distance past the boundary (can be negative).
fn rubber_band(offset: f32, dim: f32) -> f32 {
    if dim <= 0.0 || offset == 0.0 {
        return 0.0;
    }
    let sign = offset.signum();
    let abs_off = offset.abs();
    sign * (1.0 - 1.0 / (abs_off * RUBBER_COEFF / dim + 1.0)) * dim
}

impl ScrollView {
    /// Vertical-only constructor (back-compat). Horizontal starts disabled.
    pub fn new(viewport_height: f32, content_height: f32) -> Self {
        Self::new_2d(0.0, viewport_height, 0.0, content_height)
    }

    /// Two-axis constructor.
    pub fn new_2d(
        viewport_width: f32,
        viewport_height: f32,
        content_width: f32,
        content_height: f32,
    ) -> Self {
        let spring = Spring { stiffness: 800.0, damping: 56.0, mass: 1.0 };
        Self {
            viewport_width,
            viewport_height,
            content_width,
            content_height,
            scroll_x: Animated::new(0.0).with_spring(spring),
            scroll_y: Animated::new(0.0).with_spring(spring),
            velocity_x: 0.0,
            velocity_y: 0.0,
            moves: std::collections::VecDeque::new(),
            scrolling: false,
        }
    }

    fn max_scroll_x(&self) -> f32 {
        (self.content_width - self.viewport_width).max(0.0)
    }

    fn max_scroll_y(&self) -> f32 {
        (self.content_height - self.viewport_height).max(0.0)
    }

    /// Vertical-only scroll handler (mouse wheel / trackpad). Clamps to bounds.
    pub fn on_scroll(&mut self, delta_y: f32) {
        self.on_scroll_xy(0.0, delta_y);
    }

    /// Two-axis scroll handler (mouse wheel with horizontal component, etc).
    /// Sign convention: positive `delta_y` reveals content above; positive
    /// `delta_x` reveals content to the left.
    ///
    /// Uses spring-backed target updates (nudge_target) so continuous wheel /
    /// trackpad input feels smooth — each event extends the target while the
    /// integrator chases with damped velocity, instead of stuttering jumps.
    pub fn on_scroll_xy(&mut self, delta_x: f32, delta_y: f32) {
        let max_x = self.max_scroll_x();
        let max_y = self.max_scroll_y();
        let (delta_x, delta_y) = self.redirect_wheel_axes(delta_x, delta_y);
        if delta_x != 0.0 {
            let new_x = (self.scroll_x.target() - delta_x).clamp(0.0, max_x);
            self.scroll_x.set_target(new_x);
        }
        if delta_y != 0.0 {
            let new_y = (self.scroll_y.target() - delta_y).clamp(0.0, max_y);
            self.scroll_y.set_target(new_y);
        }
    }

    /// Horizontally-dominant containers (carousels, timelines) have little or
    /// no vertical range (content ~= viewport height), so a vertical scroll
    /// gesture would be lost. A mouse wheel sends delta_x == 0; a TRACKPAD
    /// vertical swipe sends a large delta_y AND a small non-zero delta_x, so a
    /// `delta_x == 0` gate misses it and the strip barely moves. Instead, when
    /// horizontal scroll room dominates (>= 2x the vertical), route whichever
    /// input axis is larger to the x-axis. Standard carousel UX.
    ///
    /// [`Self::on_scroll_xy`] (実際に動かす) と [`Self::can_consume_wheel`]
    /// (動けるかを先に聞く) が**同じ付け替え**を通る。片方だけ変えると、
    /// 「動けると答えたのに動かない」か、その逆が起きる。
    fn redirect_wheel_axes(&self, delta_x: f32, delta_y: f32) -> (f32, f32) {
        let max_x = self.max_scroll_x();
        let max_y = self.max_scroll_y();
        if max_x > 0.0 && max_x >= max_y * 2.0 {
            if delta_x.abs() >= delta_y.abs() {
                (delta_x, 0.0) // real horizontal input — pass through 1:1
            } else {
                // A vertical wheel redirected onto a wide strip: the runtime's
                // ~20px/notch step (tuned for text lines) barely moves a wide
                // carousel — feels like a tiny scrollbar with lag. Boost it so a
                // notch travels ~1 item and the spring reads as momentum.
                (delta_y * H_WHEEL_BOOST, 0.0)
            }
        } else {
            (delta_x, delta_y)
        }
    }

    /// `delta_x` の向きへまだ動けるか。符号は [`Self::on_scroll_xy`] と同じ
    /// (負 = 右の内容を見せる = オフセットが増える)。0 なら `false`。
    ///
    /// ばねの**目標**で判定する。値 (表示位置) で見ると、ばねが追いついていない
    /// 間だけ「まだ動ける」と答えて、端で数ノッチ余計に消費する。
    pub fn can_scroll_x(&self, delta_x: f32) -> bool {
        Self::has_room(self.scroll_x.target(), self.max_scroll_x(), delta_x)
    }

    /// [`Self::can_scroll_x`] の縦版。
    pub fn can_scroll_y(&self, delta_y: f32) -> bool {
        Self::has_room(self.scroll_y.target(), self.max_scroll_y(), delta_y)
    }

    fn has_room(target: f32, max: f32, delta: f32) -> bool {
        // 0.5px 未満の残りは「端」とみなす。sub-pixel の余りで 1 ノッチ食うと、
        // 外側へ渡るべきホイールが内側で消える。
        const EPS: f32 = 0.5;
        if delta < 0.0 {
            target < max - EPS
        } else if delta > 0.0 {
            target > EPS
        } else {
            false
        }
    }

    /// このホイール入力を [`Self::on_scroll_xy`] に渡したら、実際に動くか。
    ///
    /// ランタイムは**動けるコンテナだけ**にホイールを消費させ、端に居るコンテナは
    /// 素通しして外側 (最終的にアプリ) へ渡す。判定は主軸 (絶対値の大きい方) で
    /// 行う: 縦リストの上で斜めに払ったとき、小さな横成分だけを理由に消費して
    /// しまうと、外側のページが二度と動かない。
    pub fn can_consume_wheel(&self, delta_x: f32, delta_y: f32) -> bool {
        let (dx, dy) = self.redirect_wheel_axes(delta_x, delta_y);
        if dx.abs() >= dy.abs() {
            self.can_scroll_x(dx)
        } else {
            self.can_scroll_y(dy)
        }
    }

    /// Mark a touch drag as starting on this container. Cancels any active
    /// fling so the finger "grabs" the scrolling content.
    pub fn begin_drag(&mut self) {
        self.velocity_x = 0.0;
        self.velocity_y = 0.0;
        self.moves.clear();
        self.scrolling = true;
    }

    /// Apply a per-axis drag delta in logical pixels. When past a boundary
    /// the delta is attenuated via a rubber-band curve and the displayed
    /// scroll offset can go beyond `[0, max_scroll]`. On release the
    /// [`Animated`] spring pulls it back to the nearest edge.
    /// Sign: positive `dy` reveals content above, positive `dx` reveals
    /// content to the left.
    pub fn drag_by(&mut self, dx: f32, dy: f32, dt: f32) {
        // Compute the immutable reads up-front — the `&mut self.scroll_*`
        // borrow below makes `self.max_scroll_*()` illegal once passed in.
        let max_x = self.max_scroll_x();
        let max_y = self.max_scroll_y();
        let vw = self.viewport_width;
        let vh = self.viewport_height;
        drag_axis(&mut self.scroll_x, dx, max_x, vw);
        drag_axis(&mut self.scroll_y, dy, max_y, vh);
        self.track_velocity(dx, dy, dt);
        if max_x <= 0.0 {
            self.velocity_x = 0.0;
        }
        if max_y <= 0.0 {
            self.velocity_y = 0.0;
        }
    }

    /// 離したときに滑らせる速さ: 直前 [`FLING_WINDOW`] の平均。`dt` が 0 の動き
    /// (指を付けて最初の 1 回) は、いつからの動きか分からないので数えない。
    fn track_velocity(&mut self, dx: f32, dy: f32, dt: f32) {
        if dt >= FLING_WINDOW {
            self.moves.clear();
        } else if dt > 0.0 {
            self.moves.push_back((dt, dx, dy));
        }
        let mut time: f32 = self.moves.iter().map(|m| m.0).sum();
        while let Some(&(first, ..)) = self.moves.front()
            && time - first >= FLING_WINDOW
        {
            time -= first;
            self.moves.pop_front();
        }
        let time = time.max(self.moves.len() as f32 * MIN_MOVE_INTERVAL);
        let (x, y) = self.moves.iter().fold((0.0, 0.0), |(x, y), m| (x + m.1, y + m.2));
        let speed = |d: f32| if time > 0.0 { (d / time).clamp(-MAX_FLING_VELOCITY, MAX_FLING_VELOCITY) } else { 0.0 };
        self.velocity_x = speed(x);
        self.velocity_y = speed(y);
    }

    /// Finish a touch drag. If the displayed scroll is past a boundary,
    /// target the nearest edge so the spring bounces back; otherwise leave
    /// `velocity` captured from [`drag_by`] so the next [`tick`] flings.
    pub fn end_drag(&mut self) {
        self.scrolling = false;
        self.moves.clear();
        // Compute bounds first — `&mut self.scroll_*` below blocks any
        // `self.max_scroll_*()` read.
        let max_x = self.max_scroll_x();
        let max_y = self.max_scroll_y();
        end_drag_axis(&mut self.scroll_x, &mut self.velocity_x, max_x);
        end_drag_axis(&mut self.scroll_y, &mut self.velocity_y, max_y);
    }

    /// [`Self::end_drag`]、最後の動きから `still` 秒たって離したとき。指が止まって
    /// いたなら、止まる前の速さで滑り出さない。
    pub fn end_drag_after(&mut self, still: f32) {
        if still >= FLING_WINDOW {
            self.velocity_x = 0.0;
            self.velocity_y = 0.0;
        }
        self.end_drag();
    }

    /// Cancel any in-progress fling (e.g. on `TouchPhase::Cancelled`).
    pub fn cancel_fling(&mut self) {
        self.velocity_x = 0.0;
        self.velocity_y = 0.0;
        self.moves.clear();
        self.scrolling = false;
        // Snap back to bounds if we were past them.
        let cx = self.scroll_x.value().clamp(0.0, self.max_scroll_x());
        let cy = self.scroll_y.value().clamp(0.0, self.max_scroll_y());
        self.scroll_x.set_target(cx);
        self.scroll_y.set_target(cy);
    }

    /// Smooth scroll to a Y position (uses spring animation). Vertical-only
    /// for back-compat; use [`smooth_scroll_to_xy`] for 2D.
    pub fn smooth_scroll_to(&mut self, y: f32) {
        self.scroll_y.set_target(y.clamp(0.0, self.max_scroll_y()));
    }

    pub fn smooth_scroll_to_xy(&mut self, x: f32, y: f32) {
        self.scroll_x.set_target(x.clamp(0.0, self.max_scroll_x()));
        self.scroll_y.set_target(y.clamp(0.0, self.max_scroll_y()));
    }

    /// 見えている所を動かさずに、縦位置を `dy` だけその場でずらす（スクロールアンカリング）。
    ///
    /// 仮想化したリストで、画面より上の行が見積りと違う高さで入ってきたとき、
    /// 読んでいる行が `dy` だけ下へ押し出される。位置を同じだけ足せば相殺できる。
    ///
    /// [`Self::smooth_scroll_to`] では代わりにならない — あれは目標を置き直すので、
    /// ばねで数フレームかけて動き（その間ずれが見える）、慣性スクロールの行き先も
    /// 上書きしてしまう。ここは値・目標を同時に平行移動するだけで、ばねも慣性も
    /// そのまま続く。
    ///
    /// 上端より上へは行かない（負の位置はゴム引き領域なので、ずらしで入れない）。
    /// 下端側はクランプしない — 呼ばれるのは中身の高さが変わった直後で、
    /// `content_height` はまだ前フレームの値だから。新しい高さが入った時点で
    /// [`Self::set_content_height`] が範囲外の目標を引き戻す。
    pub fn shift_y(&mut self, dy: f32) {
        let floor = -self.scroll_y.value().min(self.scroll_y.target()).max(0.0);
        self.scroll_y.offset_by(dy.max(floor));
    }

    /// Set content height (e.g., when items change).
    ///
    /// 範囲外に出た**目標**だけを引き戻す。 値ではない — 詳しくは
    /// [`Self::set_content_width`]。
    pub fn set_content_height(&mut self, height: f32) {
        self.content_height = height;
        let max_y = self.max_scroll_y();
        if self.scroll_y.target() > max_y {
            self.scroll_y.set_target(max_y);
        }
    }

    /// Set content width (e.g., when the time axis changes span).
    ///
    /// 中身が縮んで届かなくなった**目標**を、新しい範囲の端へ引き戻す。
    ///
    /// 見るのが**今の値ではなく目標**なのが肝 ([#83])。ランタイムの 1 フレームは
    /// 「中身を測って入れる (ここ) → `scroll_intents()` を適用する」の順なので、
    /// 値で判定すると**縮んだ直後の数フレーム**を巻き込む — ばねはまだ新しい
    /// 最大値より外に居るから、毎フレームここが `set_target(max)` を撃ち、
    /// アプリが頼んだ位置を上書きしてしまう。`scroll_intents` は 1 回しか出ない
    /// ので、以後は誰も戻さず**最大値の位置で止まる**。「期間を変えたら時間軸を
    /// 左端へ戻す」がまさにこの形で、`ScrollIntent` がいちばん要る場面で
    /// 黙って捨てられていた。
    ///
    /// 目標で判定すれば「範囲外の目標は範囲内へ」は残り、範囲内へ**向かっている**
    /// 途中の目標は潰れない。値そのものが範囲外なのは、ばねが追いつけば解消する。
    ///
    /// [#83]: https://github.com/Mutafika/sabitori/issues/83
    pub fn set_content_width(&mut self, width: f32) {
        self.content_width = width;
        let max_x = self.max_scroll_x();
        if self.scroll_x.target() > max_x {
            self.scroll_x.set_target(max_x);
        }
    }

    pub fn set_content_size(&mut self, width: f32, height: f32) {
        self.set_content_width(width);
        self.set_content_height(height);
    }

    /// Vertical-only scrollTo (back-compat).
    pub fn scroll_to(&mut self, y: f32) {
        self.smooth_scroll_to(y);
    }

    pub fn scroll_to_xy(&mut self, x: f32, y: f32) {
        self.smooth_scroll_to_xy(x, y);
    }

    pub fn tick(&mut self, dt: f32) {
        self.scroll_x.tick(dt);
        self.scroll_y.tick(dt);

        if !self.scrolling && dt > 0.0 {
            let max_x = self.max_scroll_x();
            let max_y = self.max_scroll_y();
            fling_axis(&mut self.scroll_x, &mut self.velocity_x, dt, max_x);
            fling_axis(&mut self.scroll_y, &mut self.velocity_y, dt, max_y);
        }
    }

    /// True if scroll springs are still settling or fling velocity is non-trivial.
    pub fn is_animating(&self) -> bool {
        self.scroll_x.running
            || self.scroll_y.running
            || self.velocity_x.abs() > FLING_EPSILON
            || self.velocity_y.abs() > FLING_EPSILON
    }

    /// Get the range of visible items given item height.
    pub fn visible_range(&self, item_height: f32) -> (usize, usize) {
        let scroll = self.scroll_y.value();
        let first = (scroll / item_height).floor() as usize;
        let count = (self.viewport_height / item_height).ceil() as usize + 2;
        (first, first + count)
    }

    /// Vertical scrollbar thumb position and size (0..1 range).
    pub fn scrollbar(&self) -> (f32, f32) {
        scrollbar_metrics(
            self.scroll_y.value(),
            self.content_height,
            self.viewport_height,
        )
    }

    /// Horizontal scrollbar thumb position and size (0..1 range).
    pub fn scrollbar_x(&self) -> (f32, f32) {
        scrollbar_metrics(
            self.scroll_x.value(),
            self.content_width,
            self.viewport_width,
        )
    }
}

fn scrollbar_metrics(scroll: f32, content: f32, viewport: f32) -> (f32, f32) {
    if content <= viewport {
        return (0.0, 1.0);
    }
    let ratio = viewport / content;
    let position = (scroll / (content - viewport)).clamp(0.0, 1.0);
    (position * (1.0 - ratio), ratio)
}

/// Apply a drag delta along one axis, with rubber-band resistance past bounds.
///
/// 中身が収まっている向き (`max_scroll` が 0) は動かさない。縦にしか流れない
/// 一覧を指で横に引くと、ゴムで伸びて左右にぐらついていた (iOS も既定では
/// 収まっている向きに弾まない)。
fn drag_axis(
    anim: &mut Animated<f32>,
    delta: f32,
    max_scroll: f32,
    viewport: f32,
) {
    if delta == 0.0 || max_scroll <= 0.0 {
        return;
    }
    let cur = anim.target();
    let raw_new = cur - delta;

    // If the NEW position would be past a boundary, attenuate the delta so
    // movement slows asymptotically as the user pulls further.
    let displayed_new = if raw_new < 0.0 {
        -rubber_band(-raw_new, viewport.max(1.0))
    } else if raw_new > max_scroll {
        max_scroll + rubber_band(raw_new - max_scroll, viewport.max(1.0))
    } else {
        raw_new
    };
    anim.set_immediate(displayed_new);
}

/// Handle the end-of-drag transition for one axis: if past a boundary, the
/// spring pulls back; otherwise velocity is left in place for fling.
fn end_drag_axis(anim: &mut Animated<f32>, velocity: &mut f32, max_scroll: f32) {
    let cur = anim.value();
    if cur < 0.0 {
        *velocity = 0.0;
        anim.set_target(0.0);
    } else if cur > max_scroll {
        *velocity = 0.0;
        anim.set_target(max_scroll);
    }
    // Within bounds → velocity retained, fling starts on next tick.
}

/// Integrate one tick of fling along one axis. Clips at boundary, zeroing
/// velocity; the Animated spring (if target differs) handles bounce-back.
fn fling_axis(anim: &mut Animated<f32>, velocity: &mut f32, dt: f32, max_scroll: f32) {
    if velocity.abs() <= 0.5 {
        return;
    }
    let cur = anim.target();
    let new_pos = (cur - *velocity * dt).clamp(0.0, max_scroll);
    anim.set_immediate(new_pos);
    if new_pos == 0.0 || new_pos == max_scroll {
        *velocity = 0.0;
    } else {
        *velocity *= (-FLING_DECAY * dt).exp();
        if velocity.abs() < FLING_EPSILON {
            *velocity = 0.0;
        }
    }
}

#[cfg(test)]
mod wheel_room_tests {
    use super::*;

    /// 300px の窓に 1000px の中身 (縦だけ動く)。
    fn vertical() -> ScrollView {
        ScrollView::new(300.0, 1000.0)
    }

    /// 上端では下向き (負の delta_y) にだけ動ける。
    #[test]
    fn at_the_top_only_scrolling_down_has_room() {
        let sv = vertical();
        assert!(sv.can_scroll_y(-20.0), "下へは動ける");
        assert!(!sv.can_scroll_y(20.0), "上端なので上へは動けない");
        assert!(!sv.can_scroll_y(0.0), "0 は動かない");
    }

    /// 下端まで送ったら、上向きにだけ動ける。判定はばねの**目標**で行うので、
    /// 表示位置がまだ追いついていなくても「端」と答える。
    #[test]
    fn at_the_bottom_only_scrolling_up_has_room_even_before_the_spring_settles() {
        let mut sv = vertical();
        sv.on_scroll_xy(0.0, -5000.0);
        assert!(sv.scroll_y.value() < 100.0, "前提: ばねはまだ追いついていない");
        assert!(!sv.can_scroll_y(-20.0), "目標が下端なら、もう下へは消費しない");
        assert!(sv.can_scroll_y(20.0));
    }

    /// 縦リストの上で斜めに払ったとき、判定は主軸 (縦) で行う。小さな横成分を
    /// 理由に「動ける」と答えると、下端で外側へ渡らない。
    #[test]
    fn diagonal_input_is_judged_on_the_dominant_axis() {
        let mut sv = vertical();
        sv.on_scroll_xy(0.0, -5000.0);
        assert!(!sv.can_consume_wheel(3.0, -30.0), "下端: 主軸が縦で動けない → 消費しない");
        assert!(sv.can_consume_wheel(3.0, 30.0), "上向きなら動ける");
    }

    /// 横だけ動くコンテナ (カルーセル) は、縦ホイールを横へ付け替えて判定する。
    /// `on_scroll_xy` と同じ付け替えなので、「動ける」と答えた入力は実際に動く。
    #[test]
    fn carousel_redirect_is_shared_between_asking_and_moving() {
        let mut sv = ScrollView::new_2d(300.0, 100.0, 3000.0, 100.0);
        assert!(sv.can_consume_wheel(0.0, -20.0), "縦ホイールでも横へ動ける");
        sv.on_scroll_xy(0.0, -20.0);
        assert!(sv.scroll_x.target() > 0.0, "実際に横へ動いた");

        sv.on_scroll_xy(0.0, -100_000.0);
        assert!(!sv.can_consume_wheel(0.0, -20.0), "右端では縦ホイールも消費しない");
        assert!(sv.can_consume_wheel(0.0, 20.0), "戻る向きなら動ける");
    }

    /// 縦にしか流れない一覧を指で斜めに引いても、横には動かない (ゴムでも伸びない)。
    /// 中身が収まっている縦も同じ。
    #[test]
    fn a_finger_does_not_stretch_an_axis_whose_content_fits() {
        let mut sv = vertical();
        sv.drag_by(-40.0, -30.0, 0.016);
        assert_eq!(sv.scroll_x.target(), 0.0, "横は動かない");
        assert!(sv.scroll_y.target() > 0.0, "縦は動く");
        let mut short = ScrollView::new(300.0, 200.0);
        short.drag_by(0.0, 50.0, 0.016);
        assert_eq!(short.scroll_y.target(), 0.0, "収まっている縦も伸びない");
    }

    /// 中身が窓に収まっていれば、どの向きにも動けない。
    #[test]
    fn content_that_fits_never_has_room() {
        let sv = ScrollView::new(300.0, 200.0);
        assert!(!sv.can_consume_wheel(0.0, -20.0));
        assert!(!sv.can_consume_wheel(0.0, 20.0));
        assert!(!sv.can_consume_wheel(-20.0, 0.0));
    }
}

#[cfg(test)]
mod fling_tests {
    use super::*;

    /// `moves` (`(dy, dt)`) で引いて離した後の速さ。
    fn lifted(moves: &[(f32, f32)]) -> f32 {
        let mut sv = ScrollView::new(300.0, 100_000.0);
        sv.scroll_y.set_immediate(50_000.0);
        sv.begin_drag();
        for &(dy, dt) in moves {
            sv.drag_by(0.0, dy, dt);
        }
        sv.end_drag();
        sv.velocity_y
    }

    /// 同じ弾き方なら、動きが 1 つずつ届いても、描画の間にたまって 2 つずつまとめて
    /// 届いても、ほぼ同じ速さで滑る (前は最後の 1 回の間隔だけで決まり、上限まで跳ねた)。
    #[test]
    fn bunched_moves_lift_at_the_same_speed() {
        let f = 1.0 / 120.0;
        let one_by_one: Vec<_> = std::iter::once((20.0, 0.0)).chain((0..9).map(|_| (20.0, f))).collect();
        let bunched: Vec<_> = (0..5).flat_map(|i| [(20.0, if i == 0 { 0.0 } else { 2.0 * f }), (20.0, 3e-5)]).collect();
        let (a, b) = (lifted(&one_by_one), lifted(&bunched));
        assert!((a - 2400.0).abs() < 1.0, "{a}");
        assert!((b / a - 1.0).abs() < 0.2, "{a} と {b}");
        // 全部がひとまとめでも、際限なく速くはならない。
        let c = lifted(&[(20.0, 0.0), (20.0, 3e-5), (20.0, 3e-5), (20.0, 3e-5)]);
        assert!((c / a - 1.0).abs() < 0.2, "{a} と {c}");
    }

    /// 引いてから指を止めて離したら滑らない。弾く前のゆっくりした動きは数えない。
    #[test]
    fn only_the_last_moments_count() {
        let mut sv = ScrollView::new(300.0, 1000.0);
        sv.begin_drag();
        for _ in 0..5 {
            sv.drag_by(0.0, -20.0, 0.008);
        }
        sv.end_drag_after(0.3);
        assert_eq!(sv.velocity_y, 0.0);
        let mut moves = vec![(1.0, 0.016); 30];
        moves.extend([(20.0, 0.01); 12]);
        assert!((lifted(&moves) - 2000.0).abs() < 1.0);
    }
}

#[cfg(test)]
mod resize_tests {
    use super::*;

    /// 800px の窓に 3000px の時間軸 (横に 2200 動ける)。
    fn gantt() -> ScrollView {
        ScrollView::new_2d(800.0, 400.0, 3000.0, 400.0)
    }

    /// **範囲内へ向かっている目標を、縮みが潰さないこと** ([#83])。
    ///
    /// ランタイムの 1 フレームは「中身を測って入れる → `scroll_intents()` を
    /// 適用する」の順。値で判定していた頃は、縮んだ直後の数フレームで
    /// ばねがまだ新しい最大値の外に居るため、毎フレームここが
    /// `set_target(max)` を撃ち、アプリが頼んだ位置を上書きしていた。
    ///
    /// [#83]: https://github.com/Mutafika/sabitori/issues/83
    #[test]
    fn shrinking_does_not_eat_a_target_that_is_already_in_range() {
        let mut sv = gantt();
        sv.scroll_x.set_immediate(2200.0);

        // フレーム 1: 中身が 1800px に縮み (最大 1000)、同じフレームで左端を頼む。
        sv.set_content_width(1800.0);
        sv.smooth_scroll_to_xy(0.0, 0.0);
        assert_eq!(sv.scroll_x.target(), 0.0);

        // フレーム 2: ばねはまだ新しい最大値より右に居る。
        sv.tick(1.0 / 60.0);
        assert!(
            sv.scroll_x.value() > 1000.0,
            "前提が崩れている: ばねが 1 フレームで追いついてしまった ({})",
            sv.scroll_x.value()
        );
        sv.set_content_width(1800.0);

        assert_eq!(sv.scroll_x.target(), 0.0, "頼んだ目標が上書きされた");
    }

    /// 縦も同じ ([`ScrollView::set_content_height`])。横だけ直すと、
    /// 行数が減る表 (絞り込み) で同じことが起きる。
    #[test]
    fn shrinking_does_not_eat_a_vertical_target_either() {
        let mut sv = ScrollView::new_2d(400.0, 600.0, 400.0, 3000.0);
        sv.scroll_y.set_immediate(2400.0);

        sv.set_content_height(1800.0); // 最大 1200
        sv.smooth_scroll_to(0.0);
        sv.tick(1.0 / 60.0);
        assert!(sv.scroll_y.value() > 1200.0, "前提: ばねはまだ追いついていない");
        sv.set_content_height(1800.0);

        assert_eq!(sv.scroll_y.target(), 0.0, "頼んだ目標が上書きされた");
    }

    /// **範囲の外に残った目標は、これまでどおり引き戻すこと。** ここが消えると、
    /// 中身が縮んだあと誰も頼まなければ、空白を映したままになる。
    #[test]
    fn shrinking_still_pulls_an_out_of_range_target_in() {
        let mut sv = gantt();
        sv.scroll_x.set_immediate(2200.0);

        sv.set_content_width(1000.0); // 最大 200

        assert_eq!(sv.scroll_x.target(), 200.0);
    }

    /// 中身が**伸びた**ときは何も動かさない (目標は必ず範囲内なので)。
    #[test]
    fn growing_leaves_the_target_alone() {
        let mut sv = gantt();
        sv.smooth_scroll_to_xy(1500.0, 0.0);

        sv.set_content_width(9000.0);

        assert_eq!(sv.scroll_x.target(), 1500.0);
    }
}
