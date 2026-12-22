//! 別窓 ([`ExtraWindow`](crate::declarative::ExtraWindow)) 1 枚ぶんのポインタの状態 —
//! ホバー、押下とその処理 (`.click`)、管理スクロール (`.scroll(id)`)、掴める帯
//! (`.scrollbar_grab`)。
//!
//! 主窓は同じものを `AppState` に直に持っている。判断は同じ部品
//! ([`resolve_hover`] / [`LiveState`] / [`Bars`] / [`WheelLatch`] / `scroll_sync`) を
//! 通すので、別窓だけ違う動きにはならない。GPU 資源を持たないので、窓無しにテストから叩ける。
//!
//! 別窓で**まだ無い**もの: tooltip (別窓は overlay を描かない)、ドラッグ、テキスト選択、
//! 文字を打つ欄 (焦点は主窓が持つ)。

use std::collections::HashMap;
use std::rc::Rc;

use sabitori_core::build::BuildResult;
use sabitori_core::{Action, Cursor, Element, Managed, ScrollInfo, ViewContext};
use sabitori_input::WheelPhase;
use sabitori_widgets::{PresenceAnimator, ScrollView, StyleAnimator};

use crate::runtime_shared::{action_for, resolve_hover, Bars, LiveState};
use crate::scroll_sync::{self, WheelLatch, MAX_RELAYOUT_STREAK};

#[derive(Default)]
pub(crate) struct ExtraPointer {
    /// 窓の中のポインタ位置 (論理 px)。
    pub(crate) mouse: (f32, f32),
    /// 指が乗っている要素 (`ViewContext::hovered`)。
    pub(crate) hovered: Option<String>,
    /// 押している要素 (`.active()` の見た目)。離すまで。
    pub(crate) pressed: Option<String>,
    /// 指の下の要素が求めるカーソル。`None` は矢印。
    pub(crate) cursor: Option<Cursor>,
    /// 管理スクロールの状態。主窓の `scroll_states` とは別で、id は窓ごと。
    pub(crate) scroll_states: HashMap<String, ScrollView>,
    /// `view_for` の `.click` が結んだ処理。
    actions: Vec<(String, Action)>,
    /// `view_for` に置いた、ばねを持つ部品 (`modal` など)。
    managed: Vec<(String, Rc<dyn Managed>)>,
    style_animator: StyleAnimator,
    presence_animator: PresenceAnimator,
    bars: Bars,
    wheel_latch: WheelLatch,
    /// 寸法の食い違いで続けて組み直した回数 (主窓の `relayout_streak` と同じ)。
    relayout_streak: u8,
}

impl ExtraPointer {
    /// 指が動いた。見た目が変わる (描き直しが要る) なら `true`。
    pub(crate) fn moved(&mut self, build: Option<&BuildResult>, x: f32, y: f32) -> bool {
        self.mouse = (x, y);
        // 帯を掴んでいる間は帯の話だけ (主窓と同じ — 掴んだまま中身の上を横切る)。
        let (grabbed, repaint) = self.bars.moved(build, &mut self.scroll_states, x, y);
        if grabbed {
            return true;
        }
        let hit = build.map(|b| resolve_hover(b, x, y)).unwrap_or_default();
        let changed = self.hovered != hit.hovered_id;
        self.hovered = hit.hovered_id;
        self.cursor = hit.cursor;
        changed || repaint
    }

    /// 指が窓の縁の持ち手 (`ExtraWindow::resize_handles`) の上に来た。下の物はホバー
    /// せず (帯の明かりも消す)、カーソルは `cursor` (大きさ変えの矢印)。主窓の持ち手と同じ。
    /// 描き直しが要るなら `true`。
    pub(crate) fn over_handle(&mut self, x: f32, y: f32, cursor: Cursor) -> bool {
        self.mouse = (x, y);
        self.cursor = Some(cursor);
        let (_, bar) = self.bars.moved(None, &mut self.scroll_states, x, y);
        self.hovered.take().is_some() || bar
    }

    /// 帯を掴んでいる (離すまで)。
    pub(crate) fn holding_bar(&self) -> bool {
        self.bars.held().is_some()
    }

    /// 指が窓の外へ出た。ホバーを外す。描き直しが要るなら `true`。
    pub(crate) fn left(&mut self) -> bool {
        // 帯を掴んだまま外へ出ても掴んだまま (離しで放す)。
        if self.bars.held().is_some() {
            return false;
        }
        let (_, bar) = self.bars.moved(None, &mut self.scroll_states, self.mouse.0, self.mouse.1);
        self.cursor = None;
        self.hovered.take().is_some() || bar
    }

    /// 主ボタンの押しで帯を掴んだら `true`。押しはそこで終わり、アプリへ渡さない。
    pub(crate) fn grab_bar(&mut self, build: Option<&BuildResult>) -> bool {
        let (x, y) = self.mouse;
        self.bars.press(build, &mut self.scroll_states, x, y)
    }

    /// 主ボタンの離し。見た目が変わるなら `true`。
    pub(crate) fn release(&mut self) -> bool {
        let held = self.bars.release();
        self.pressed.take().is_some() || held
    }

    /// ホイール。カーソルの下の管理スクロールが受けたら `true` (アプリには渡さない)。
    /// 受け方は主窓と同じ: その向きに動ける内側から、トラックパッドは 1 ジェスチャの
    /// 間だけ届け先を固定、Shift + 刻みホイールは横へ。
    pub(crate) fn wheel(
        &mut self,
        build: Option<&BuildResult>,
        delta: (f32, f32),
        precise: bool,
        phase: WheelPhase,
        shift: bool,
    ) -> bool {
        let Some(build) = build else { return false };
        let (x, y) = self.mouse;
        let (dx, dy) = crate::input_router::shift_wheel_sideways(delta.0, delta.1, precise, shift);
        self.wheel_latch
            .route(build, &mut self.scroll_states, x, y, dx, dy, precise, phase)
    }

    /// `id` を押したときの処理 (`.click`)。
    pub(crate) fn action_for(&self, id: &str) -> Option<Action> {
        action_for(&self.actions, id)
    }

    pub(crate) fn advance(&mut self, dt: f32) {
        scroll_sync::tick_all(&mut self.scroll_states, dt);
        self.style_animator.tick(dt);
        self.presence_animator.tick(dt);
        for (_, part) in &self.managed {
            part.advance(dt);
        }
    }

    /// スクロール・見た目・入退場・部品のばねのどれかが動いている (毎フレーム描き直す)。
    pub(crate) fn animating(&self) -> bool {
        self.scroll_states.values().any(|sv| sv.is_animating())
            || self.style_animator.is_animating()
            || self.presence_animator.has_animations()
            || self.managed.iter().any(|(_, part)| part.animating())
    }

    /// `ViewContext::presence` に渡す値。
    pub(crate) fn presence(&self) -> HashMap<String, f32> {
        self.presence_animator.all_progress()
    }

    /// `ViewContext::scroll_states` に渡す値。
    pub(crate) fn scroll_info(&self) -> HashMap<String, ScrollInfo> {
        self.scroll_states
            .iter()
            .map(|(id, sv)| {
                (
                    id.clone(),
                    ScrollInfo {
                        scroll_x: sv.scroll_x.value(),
                        scroll_y: sv.scroll_y.value(),
                        viewport_width: sv.viewport_width,
                        viewport_height: sv.viewport_height,
                        content_width: sv.content_width,
                        content_height: sv.content_height,
                    },
                )
            })
            .collect()
    }

    /// `view_for(ctx)` の木を組む前に: `.click` の処理と部品を引き取り、今の見た目を当てる。
    pub(crate) fn before_build(&mut self, root: &mut Element, ctx: &ViewContext) {
        self.actions = ctx.take_actions();
        self.managed = ctx.take_managed();
        LiveState {
            theme: &ctx.theme,
            hovered: &self.hovered,
            pressed: &self.pressed,
            style: &mut self.style_animator,
            presence: &mut self.presence_animator,
            scroll_states: &mut self.scroll_states,
            bars: &self.bars,
        }
        .apply(&mut [root]);
    }

    /// 組んだあと: 測れた寸法を管理スクロールへ。`seen` (`view_for` に渡した寸法) と
    /// 食い違えば、もう 1 枚組む (`true`)。続けては [`MAX_RELAYOUT_STREAK`] 回まで。
    pub(crate) fn after_build(
        &mut self,
        build: &BuildResult,
        seen: &HashMap<String, ScrollInfo>,
    ) -> bool {
        scroll_sync::apply_scroll_measures(build, &mut self.scroll_states);
        if !scroll_sync::measures_moved(seen, &self.scroll_states) {
            self.relayout_streak = 0;
            return false;
        }
        if self.relayout_streak >= MAX_RELAYOUT_STREAK {
            return false;
        }
        self.relayout_streak += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::StubMeasure;
    use sabitori_core::build::build_tree_measured;
    use sabitori_core::render_list::RenderCommand;
    use sabitori_core::{button, div, text, AppTheme, Color, Dimension, Point, Px};
    use sabitori_widgets::{modal, ModalState, ModalStyle};

    const W: f32 = 400.0;
    const H: f32 = 300.0;

    /// `view_for` に渡す `ctx` (ランタイムの `redraw_extra` と同じ欄を埋める)。
    fn ctx(p: &ExtraPointer) -> ViewContext<'static> {
        ViewContext {
            width: W,
            height: H,
            safe_area: Default::default(),
            window_controls: None,
            window_state: Default::default(),
            hovered: p.hovered.clone(),
            focused: None,
            mouse_x: p.mouse.0,
            mouse_y: p.mouse.1,
            shift_held: false,
            cmd_held: false,
            scroll_states: p.scroll_info(),
            tooltip: None,
            drag: None,
            textures: Default::default(),
            theme: AppTheme::default(),
            presence: p.presence(),
            images: None,
            scale_factor: 1.0,
            mono_advance: 0.6,
            measurer: None,
            managed: Default::default(),
            actions: Default::default(),
            text_selection: None,
            checks: Default::default(),
        }
    }

    /// `view_for` を組む 1 周 (ランタイムの `redraw_extra` と同じ並び)。
    fn frame(p: &mut ExtraPointer, view: impl Fn(&ViewContext) -> Element) -> BuildResult {
        let ctx = ctx(p);
        let mut root = view(&ctx);
        p.before_build(&mut root, &ctx);
        let build = build_tree_measured(&root, W, H, &StubMeasure);
        p.after_build(&build, &ctx.scroll_states);
        build
    }

    /// 動いている物が落ち着くまで回して、最後の 1 枚を返す。
    fn settle(p: &mut ExtraPointer, view: impl Fn(&ViewContext) -> Element) -> BuildResult {
        for _ in 0..120 {
            let build = frame(p, &view);
            p.advance(1.0 / 60.0);
            if !p.animating() {
                return build;
            }
        }
        panic!("落ち着かない");
    }

    fn button_view() -> Element {
        div().w(Px(W)).h(Px(H)).child(
            div()
                .id("close")
                .w(Px(40.0))
                .h(Px(40.0))
                .bg(Color::from_hex("#202020"))
                .hover(|s| s.bg(Color::from_hex("#404040")))
                .cursor(Cursor::Pointer),
        )
    }

    fn list_view() -> Element {
        let rows: Vec<Element> = (0..50).map(|i| text(format!("row {i}")).h(Px(20.0))).collect();
        div().w(Px(W)).h(Px(H)).flex_col().child(
            div()
                .scroll("pane")
                .flex_col()
                .h(Dimension::Px(200.0))
                .children(rows),
        )
    }

    #[test]
    fn hovering_a_button_reports_it_and_its_cursor() {
        let mut p = ExtraPointer::default();
        let build = frame(&mut p, |_| button_view());
        assert!(p.moved(Some(&build), 20.0, 20.0), "乗ったら描き直す");
        assert_eq!(p.hovered.as_deref(), Some("close"));
        assert_eq!(p.cursor, Some(Cursor::Pointer));
        assert!(!p.moved(Some(&build), 22.0, 22.0), "乗ったまま動いても描き直さない");
        assert!(p.moved(Some(&build), 200.0, 200.0), "外れたら描き直す");
        assert_eq!(p.hovered, None);
        assert_eq!(p.cursor, None);
    }

    #[test]
    fn the_hover_style_is_folded_in_before_the_build() {
        let mut p = ExtraPointer::default();
        let build = frame(&mut p, |_| button_view());
        p.moved(Some(&build), 20.0, 20.0);
        let mut root = button_view();
        let ctx = ctx(&p);
        p.before_build(&mut root, &ctx);
        assert_eq!(root.children[0].style.background, Color::from_hex("#404040"));
    }

    /// `button()` は色をばねで動かす。別窓にばねが無かった頃は、色だけが変わらなかった。
    #[test]
    fn a_button_changes_color_under_the_pointer() {
        let view = |_: &ViewContext| div().child(button("閉じる").id("close"));
        let fill = |build: &BuildResult| {
            build.render_list.commands.iter().find_map(|c| match c {
                RenderCommand::Rect(r) => Some(r.fill_color),
                _ => None,
            })
        };
        let mut p = ExtraPointer::default();
        let build = frame(&mut p, view);
        assert_eq!(fill(&build), None, "素の button() は塗りを持たない");
        p.moved(Some(&build), 10.0, 10.0);
        let build = settle(&mut p, view);
        let lit = fill(&build).expect("乗ったら塗りが出る");
        assert!(lit.a > 0.99, "{lit:?}");
    }

    /// `.click(ctx, id, ..)` の処理が、別窓でも押した所の id で引けること。
    #[test]
    fn a_click_handler_is_bound_in_this_window() {
        struct App {
            closed: u32,
        }
        let view = |ctx: &ViewContext| {
            div().child(button("閉じる").click(ctx, "close", |app: &mut App| app.closed += 1))
        };
        let mut p = ExtraPointer::default();
        let build = frame(&mut p, view);
        let hit = crate::runtime_shared::press_hit(&build, Point::new(10.0, 10.0));
        let id = hit.and_then(|h| h.click).expect("押せる");
        let mut app = App { closed: 0 };
        p.action_for(&id).expect("処理がある")(&mut app);
        assert_eq!(app.closed, 1);
        assert!(p.action_for("ほか").is_none());

        // 消えたボタンの処理は残らない。
        frame(&mut p, |_| div());
        assert!(p.action_for("close").is_none());
    }

    /// ばねを持つ部品は、誰かが時間を進めないと開きかけのまま止まる。
    #[test]
    fn a_modal_opens_in_this_window() {
        let state = ModalState::default();
        let view = |ctx: &ViewContext| {
            let style = ModalStyle::from_theme(&ctx.theme);
            div().w(Px(W)).h(Px(H)).children(modal(ctx, "m", &state, &style, "消しますか?", vec![text("戻せません")]))
        };
        let mut p = ExtraPointer::default();
        frame(&mut p, view);
        assert!(!p.animating());
        state.open();
        frame(&mut p, view);
        assert!(p.animating(), "開いている間は描き続ける");
        settle(&mut p, view);
        assert!(state.progress() > 0.99, "{}", state.progress());
    }

    #[test]
    fn leaving_the_window_drops_the_hover() {
        let mut p = ExtraPointer::default();
        let build = frame(&mut p, |_| button_view());
        p.moved(Some(&build), 20.0, 20.0);
        assert!(p.left());
        assert_eq!(p.hovered, None);
        assert_eq!(p.cursor, None);
        assert!(!p.left(), "2 回目は何も変わらない");
    }

    #[test]
    fn a_resize_handle_takes_the_hover_from_the_content_under_it() {
        let mut p = ExtraPointer::default();
        let build = frame(&mut p, |_| button_view());
        p.moved(Some(&build), 20.0, 20.0);
        // ボタンは窓の左の縁まで来ている。縁の帯の上ではボタンはホバーしない
        assert!(p.over_handle(2.0, 20.0, Cursor::ResizeEw), "ホバーが外れたので描き直す");
        assert_eq!(p.hovered, None);
        assert_eq!(p.cursor, Some(Cursor::ResizeEw));
        assert_eq!(p.mouse, (2.0, 20.0), "押した時の位置に使う");
        assert!(!p.over_handle(2.0, 21.0, Cursor::ResizeEw), "乗ったまま動いても描き直さない");
        // 帯の内側へ戻ればボタンに戻る
        assert!(p.moved(Some(&build), 20.0, 20.0));
        assert_eq!(p.hovered.as_deref(), Some("close"));
        assert_eq!(p.cursor, Some(Cursor::Pointer));
    }

    #[test]
    fn a_pressed_element_stays_pressed_until_release() {
        let mut p = ExtraPointer::default();
        let build = frame(&mut p, |_| button_view());
        p.moved(Some(&build), 20.0, 20.0);
        p.pressed = crate::runtime_shared::hit_id_at(&build, 20.0, 20.0);
        assert_eq!(p.pressed.as_deref(), Some("close"));
        assert!(p.release());
        assert_eq!(p.pressed, None);
    }

    #[test]
    fn the_wheel_scrolls_the_container_under_the_pointer() {
        let mut p = ExtraPointer::default();
        let build = frame(&mut p, |_| list_view());
        let pane = &p.scroll_states["pane"];
        assert_eq!(pane.viewport_height, 200.0);
        assert!(pane.content_height > 200.0, "50 行は 200px に入らない");

        p.moved(Some(&build), 100.0, 100.0);
        assert!(p.wheel(Some(&build), (0.0, -120.0), false, WheelPhase::Moved, false));
        for _ in 0..120 {
            p.advance(1.0 / 60.0);
        }
        assert!(!p.animating(), "落ち着く");
        assert_eq!(p.scroll_states["pane"].scroll_y.value(), 120.0);
        // 次に組む木には、その位置が入る
        let seen = p.scroll_info();
        assert_eq!(seen["pane"].scroll_y, 120.0);
    }

    #[test]
    fn the_wheel_outside_any_container_is_left_to_the_app() {
        let mut p = ExtraPointer::default();
        let build = frame(&mut p, |_| list_view());
        p.moved(Some(&build), 100.0, 250.0); // 枠 (高さ 200) の下
        assert!(!p.wheel(Some(&build), (0.0, -120.0), false, WheelPhase::Moved, false));
        assert!(!p.wheel(None, (0.0, -120.0), false, WheelPhase::Moved, false), "まだ組んでいない");
    }

    #[test]
    fn a_changed_extent_asks_for_one_more_build() {
        let mut p = ExtraPointer::default();
        // 1 枚目: view はまだ枠を知らない → 測れたので、もう 1 枚
        let seen = ctx(&p);
        let mut root = list_view();
        p.before_build(&mut root, &seen);
        let build = build_tree_measured(&root, W, H, &StubMeasure);
        assert!(p.after_build(&build, &seen.scroll_states));
        // 2 枚目: 同じ寸法なら要らない
        let seen = ctx(&p);
        let mut root = list_view();
        p.before_build(&mut root, &seen);
        let build = build_tree_measured(&root, W, H, &StubMeasure);
        assert!(!p.after_build(&build, &seen.scroll_states));
    }
}
