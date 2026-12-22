//! ランタイムの、ポインタまわりの判断 (ホバー・押下対象・カーソル・入力キャプチャ・
//! 帯・重ね物の畳み込み …)。
//!
//! 0.58 までは `DeclarativeApp` (`run_declarative`) と `SceneApp` (`run_scene`) の
//! 2 ランタイムが別々にあり、「どちらで動かしても同じ答え」にするためにここへ集めて
//! いた。それでも写しは残り、直しが片方に届かずにずれた (無効なボタンが押せる・
//! キーを離したことが届かない・UI の文字が Retina で 1 倍、など)。0.59 で
//! `run_scene` も同じランタイムを回すようになり、ランタイムは 1 つになった。
//!
//! 状態 (hovered_id / last_cursor / window / …) はランタイムが持ったまま、
//! **判断だけ**をここに置く。引数が素の値なので、winit のウィンドウ無しに
//! テストから叩ける。

use std::collections::HashMap;
use std::sync::Arc;

use sabitori_core::build::BuildResult;
use sabitori_core::{element, Action, AppTheme, Cursor, Element, Point};
use sabitori_input::InputEvent;
use sabitori_widgets::{PresenceAnimator, ScrollView, StyleAnimator};
use winit::window::Window;

use crate::declarative::{DeclarativeApp, UiCapture};

/// 組む前の木に当てる、ランタイム側の状態。
pub(crate) struct LiveState<'a> {
    pub theme: &'a AppTheme,
    pub hovered: &'a Option<String>,
    pub pressed: &'a Option<String>,
    pub style: &'a mut StyleAnimator,
    pub presence: &'a mut PresenceAnimator,
    pub scroll_states: &'a mut HashMap<String, ScrollView>,
    pub bars: &'a Bars,
}

impl LiveState<'_> {
    /// いっしょに画面に出る木 (主窓なら地と重ね物、別窓なら 1 本) を、組む直前の姿にする。
    ///
    /// **画面に出る木は全部ここを通すこと。** 木ごとに手順を並べていた頃は、重ね物では
    /// hover / active / 無効の見た目が、別窓では `transition` を持つ要素 (`button()` も
    /// そう) の色が抜けていた。画面は描けるので、触ってみるまで気づかない。
    pub(crate) fn apply(self, trees: &mut [&mut Element]) {
        let LiveState { theme, hovered, pressed, style, presence, scroll_states, bars } = self;
        presence.update_presence_in(trees.iter().map(|tree| &**tree));
        for tree in trees.iter_mut() {
            presence.apply(tree);
            // テーマの塗りと字の色は、下の 2 つがどちらも読むので先に入れる。
            element::resolve_theme_tints(tree, theme);
            element::resolve_text_colors(tree, theme);
        }
        // `transitions` を持つ要素の色と濃さはばねで、残りはその場で畳む。
        style.update_in(trees.iter().map(|tree| &**tree), hovered, pressed);
        for tree in trees.iter_mut() {
            style.apply(tree);
            element::apply_state_styles(tree, hovered, pressed);
            // 重ね物の `.scroll(id)` もここで登録される。抜けると、モーダルの中の一覧が
            // 回らず、ホイールが後ろの画面へ抜ける。
            crate::scroll_sync::patch_scroll_offsets(tree, scroll_states);
            // 帯の状態はランタイムが、色は要素が持っているので、組む前に当てる。
            crate::scroll_sync::paint_bar_state(tree, bars.held(), bars.hover());
        }
    }
}

/// `id` に結びついたクリック処理 ([`Element::click`])。呼ぶ側はアプリを可変で貸すので、
/// 複製して返す。
pub(crate) fn action_for(actions: &[(String, Action)], id: &str) -> Option<Action> {
    actions.iter().find(|(bound, _)| bound == id).map(|(_, action)| action.clone())
}

/// ポインタ直下のホバー解決結果。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HoverHit {
    /// ホバー中の要素 id。
    pub hovered_id: Option<String>,
    /// その要素の tooltip。
    pub tooltip: Option<String>,
    /// 効かせるべき cursor。 `None` = 誰も指定していない (= 既定の矢印)。
    pub cursor: Option<Cursor>,
}

/// `hit_regions` からポインタ直下のホバー情報を引く。
///
/// ホバー判定と cursor 判定は**独立**に走る。 hoverable でない領域でも cursor は
/// 主張できる (テキスト入力が `Cursor::Text` を出す等) ので、 cursor は全領域を
/// 前面から舐めて最初に指定のあるものを採る。
pub(crate) fn resolve_hover(build: &BuildResult, x: f32, y: f32) -> HoverHit {
    let pt = Point::new(x, y);
    let hover_match = build
        .hit_regions
        .iter()
        .find(|r| r.hoverable && r.rect.contains(pt));
    let (hovered_id, tooltip) = match hover_match {
        Some(r) => (r.id.clone(), r.tooltip.clone()),
        None => (None, None),
    };
    let cursor = build
        .hit_regions
        .iter()
        .find(|r| r.cursor.is_some() && r.rect.contains(pt))
        .and_then(|r| r.cursor);
    HoverHit { hovered_id, tooltip, cursor }
}

/// 押した点の最前面にある、押下を受ける領域 ([`press_hit`] の答え)。
#[derive(Clone, Debug, Default)]
pub(crate) struct PressHit {
    /// 領域の id。
    pub id: Option<String>,
    /// 領域の矩形 (テキスト欄のキャレットを、押した所へ置くのに使う)。
    pub rect: sabitori_core::Rect,
    /// 焦点を受ける。
    pub focusable: bool,
    /// 鳴らすクリックの宛先。無効な要素は `None` (押下は吸う — 下の親が代わりに
    /// 鳴らない、#62)。
    pub click: Option<String>,
    /// 手前の木 (menu・modal) の領域。
    pub overlay: bool,
    /// つかんで動かせる要素の荷物。
    pub drag: Option<String>,
    /// 窓のつかみどころ (`.window_drag()`)。
    pub window_drag: bool,
    /// 窓の操作ボタン (`.window_action(..)`)。無効なら `None`。
    pub window_action: Option<sabitori_core::element::WindowAction>,
}

/// 押した点の最前面の、押下を受ける領域。意味だけの領域 (role / label だけ) は
/// 透過する (`HitRegion::is_interactive`)。
///
/// **押下の判定はこれ 1 本。** 主窓のマウス・タッチと別窓が同じ答えを見る。前は
/// 3 か所に写していて、別窓だけ無効な要素の `ExtraInput::Click` が飛んでいた。
pub(crate) fn press_hit(build: &BuildResult, pt: Point) -> Option<PressHit> {
    let region = build.hit_regions.iter().find(|r| r.is_interactive() && r.rect.contains(pt))?;
    Some(PressHit {
        id: region.id.clone(),
        rect: region.rect,
        focusable: region.focusable,
        click: if region.clickable && !region.disabled { region.id.clone() } else { None },
        overlay: region.overlay,
        drag: region.drag_data.clone(),
        window_drag: region.window_drag,
        window_action: region.window_action,
    })
}

/// Android: このタップでソフトキーボードを出すか。押した所を含む、焦点を受ける
/// 要素があれば出す。一番手前が焦点を受けない子 (端末の本体など) でも、それを包む
/// 欄が受けるなら出す。ポップアップの上では、ポップアップの中だけを見る
/// (メニューの項目を押して、下の欄のキーボードが出ないように)。
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn tap_wants_keyboard(build: &BuildResult, pt: Point) -> bool {
    let mut hits = build.hit_regions.iter().filter(|r| r.is_interactive() && r.rect.contains(pt));
    let Some(top) = hits.next() else { return false };
    top.focusable || hits.any(|r| r.overlay == top.overlay && r.focusable)
}

/// 座標の下にある、 id を持つ最前面の hit region の id。 押下対象の解決に使う。
///
/// ホバーと違って `hoverable` では絞らない — `.active()` だけを書いた要素
/// (hover_style を持たない) も押下対象になるべきなので、 `clickable`
/// (= id 付き) で見る。
pub(crate) fn hit_id_at(build: &BuildResult, x: f32, y: f32) -> Option<String> {
    let pt = Point::new(x, y);
    build
        .hit_regions
        .iter()
        .find(|r| r.clickable && r.id.is_some() && r.rect.contains(pt))
        .and_then(|r| r.id.clone())
}

/// 右クリックの宛先 (`on_right_click` に渡す id)。座標を含む最前面の押せる領域の id、
/// 無ければ `""` (空白)。
///
/// `.right_click_through()` の領域 (コンテキストメニューの幕) は飛ばして下を見る。
/// 開いたまま別の物を右クリックしたら、幕ではなくその物に届く。**2 ランタイムで
/// 1 本** — 片方だけ飛ばすと、同じアプリが走らせ方で違う動きになる。
pub(crate) fn right_click_target(build: &BuildResult, x: f32, y: f32) -> String {
    let pt = Point::new(x, y);
    build
        .hit_regions
        .iter()
        .find(|r| r.clickable && !r.right_click_through && r.rect.contains(pt))
        .and_then(|r| r.id.clone())
        .unwrap_or_default()
}

/// `Cursor` を winit の `CursorIcon` へ。
///
/// **マッピング表はここ 1 つだけ**にすること。 variant を足した時に片方の
/// ランタイムだけ更新される、が起きなくなる。
pub(crate) fn winit_cursor(cursor: Cursor) -> winit::window::CursorIcon {
    use winit::window::CursorIcon;
    match cursor {
        Cursor::Default => CursorIcon::Default,
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::Text => CursorIcon::Text,
        Cursor::Crosshair => CursorIcon::Crosshair,
        Cursor::NotAllowed => CursorIcon::NotAllowed,
        Cursor::ResizeEw => CursorIcon::EwResize,
        Cursor::ResizeNs => CursorIcon::NsResize,
        Cursor::ResizeNwse => CursorIcon::NwseResize,
        Cursor::ResizeNesw => CursorIcon::NeswResize,
    }
}

/// 解決した cursor を OS へ送る。 `None` は既定の矢印になる。
///
/// `last` と突き合わせて重複呼び出しを潰す — ポインタ移動のたびに `set_cursor`
/// を叩くのは只ではなく、 macOS の NSCursor 差し替えは視覚的なちらつきとして
/// 出ることがある。
pub(crate) fn apply_cursor(
    window: Option<&Arc<Window>>,
    last: &mut Option<Cursor>,
    cursor: Option<Cursor>,
) {
    let resolved = cursor.unwrap_or(Cursor::Default);
    if *last == Some(resolved) {
        return;
    }
    *last = Some(resolved);
    if let Some(window) = window {
        window.set_cursor(winit_cursor(resolved));
    }
}

/// 今フレームの入力キャプチャ状態。 ホスト (埋め込み側) が「この座標の入力は
/// sabitori が食う」を判断するのに使う。
pub(crate) fn ui_capture(
    build: Option<&BuildResult>,
    x: f32,
    y: f32,
    drag_active: bool,
    focused: bool,
) -> UiCapture {
    let wants_pointer = build.map(|b| b.wants_pointer(x, y)).unwrap_or(false) || drag_active;
    UiCapture { wants_pointer, wants_keyboard: focused }
}

/// アプリが主張するフォーカス ([`DeclarativeApp::desired_focus`]) を
/// `focused_id` へ当てる。 実際に変わったら `true`。
///
/// ポップアップが「開いた最初のフレームで中の入力欄を掴む」ための経路で、
/// ユーザーが先にクリックしなくても打てるようにする。 `Some` を返し続ける
/// 限り毎フレーム主張し直すので、 他所へフォーカスが移っても引き戻る。
///
/// ## なぜ関数に括り出すか
///
/// [#28](https://github.com/Mutafika/sabitori/issues/28) — この 5 行は
/// declarative ランタイムの `about_to_wait` と `scene_app` の
/// `RedrawRequested` に**手で 2 回**書かれていて、
/// [`testing::Harness`](crate::testing::Harness) にはどちらも無かった。
/// つまり `desired_focus` を使うアプリは、 **テストすると必ず
/// 「フォーカスが入らない」ように見える**。 実機では動くのに。 #19 で
/// `advance` を括り出したのと同じ穴が、 1 行下に残っていた形。
/// アプリの焦点の主張を当てる。
///
/// `once` は [`DeclarativeApp::take_focus_once`] で汲んだ「1 回だけ」の要求。
pub(crate) fn apply_desired_focus<A: DeclarativeApp>(
    app: &A,
    focused_id: &mut Option<String>,
    last_desired: &mut Option<String>,
) -> bool {
    // **1 回だけの要求が先。** こちらは「開いたら入れる」で、`desired_focus`
    // は「開いている間は出さない」。意味が違うので別の口にしてある
    // ([#75](https://github.com/Mutafika/sabitori/issues/75) の 14)。
    if let Some(once) = last_desired.take() {
        *focused_id = Some(once);
        return true;
    }
    let Some(desired) = app.desired_focus() else {
        return false;
    };
    if focused_id.as_deref() == Some(desired.as_str()) {
        return false;
    }
    *focused_id = Some(desired);
    true
}

/// [`ui_capture`] を算出し、 前回から変わっていればアプリへ通知する。
pub(crate) fn push_ui_capture<A: DeclarativeApp>(
    build: Option<&BuildResult>,
    x: f32,
    y: f32,
    drag_active: bool,
    focused: bool,
    last: &mut UiCapture,
    app: &mut A,
) {
    let capture = ui_capture(build, x, y, drag_active, focused);
    if capture != *last {
        *last = capture;
        app.on_ui_capture(capture);
    }
}

/// ランタイムが自前で抱えるアニメーターを `dt` 秒ぶん進める。
///
/// スクロールのばね / 慣性、 tooltip の hover-delay、 ドラッグ、
/// style (hover/active のトランジション)、 presence (入退場)。 アプリの
/// `tick` は**含めない** — あちらは 2 ランタイムで呼ぶ位置が違う。
///
/// ## なぜ関数に括り出すか
///
/// [#55](https://github.com/Mutafika/sabitori/issues/55) — この並びは
/// declarative の `advance` と scene_app の `RedrawRequested` に**手で 2 回**
/// 書かれていた。 tick する対象が増えたとき、 片方だけ更新されると
/// 「declarative では動くのに run_scene では動かない」という差が静かに開く。
/// 実際 `drag_manager` は scene_app にだけ tick が無い時期があった。
///
/// [`animators_running`] と**同じ並び**であることが要る。 進めているのに
/// 「動いている」と名乗らないものがあると、 lazy_render がそのアニメーションの
/// 途中でループを park する。
pub(crate) fn advance_animators(
    scroll_states: &mut std::collections::HashMap<String, sabitori_widgets::ScrollView>,
    tooltip_state: &mut sabitori_widgets::TooltipState,
    drag_manager: &mut sabitori_widgets::DragManager,
    style_animator: &mut sabitori_widgets::StyleAnimator,
    presence_animator: &mut sabitori_widgets::PresenceAnimator,
    dt: f32,
) {
    for sv in scroll_states.values_mut() {
        sv.tick(dt);
    }
    tooltip_state.tick(dt);
    drag_manager.tick(dt);
    style_animator.tick(dt);
    presence_animator.tick(dt);
}

/// [`advance_animators`] が進める対象のどれかがまだ動いているか。
///
/// **落ち着く (収束する) ものだけ**をここに入れる — テストの「落ち着くまで待つ」
/// (`Harness::settle`) がこれを見て打ち切りを決めるので、 永久に動き続けるもの
/// (キャレット点滅) を混ぜると待ち切れなくなる。
pub(crate) fn animators_running(
    scroll_states: &std::collections::HashMap<String, sabitori_widgets::ScrollView>,
    tooltip_state: &sabitori_widgets::TooltipState,
    drag_manager: &sabitori_widgets::DragManager,
    style_animator: &sabitori_widgets::StyleAnimator,
    presence_animator: &sabitori_widgets::PresenceAnimator,
) -> bool {
    scroll_states.values().any(|sv| sv.is_animating())
        || style_animator.is_animating()
        // 入退場 (presence) の最中。 見ていないと lazy_render が loop を park して、
        // 要素が出かかった/消えかかった姿で固まる。
        || presence_animator.has_animations()
        || drag_manager.is_active()
        // tooltip の hover-delay / fade 中は tick を回し続ける。無いと lazy_render が
        // loop を park して delay タイマが止まり、マウスを動かすまで tooltip が出ない。
        || tooltip_state.is_pending()
}

/// overlay の `element_index` を置く帯の下端。
///
/// 地のツリーが取り得る要素数 (数万) より十分上で、`a11y::TEXT_ID_BASE`
/// (`1 << 32`) より十分下。
pub(crate) const OVERLAY_INDEX_BASE: usize = 1 << 24;

/// 外付け overlay (`DeclarativeApp::overlay_view`) の描画と当たり領域を、
/// 地のビルドへ畳み込む。
///
/// **2 ランタイムが同じ手順を踏まなければならない所。** 2 つ在ると片方が
/// 忘れられる — 実際 [#84] の最初の版は declarative だけを直していて、
/// scene_app には同じ splice が残っていた。
///
/// # overlay の番号をずらす理由
///
/// overlay は**別のツリー**として組まれるので `element_index` が 0 から
/// 振り直される。そのまま地の `hit_regions` へ混ぜると、地の n 番目と
/// overlay の n 番目が同じ番号を名乗る。当たり判定も描画も矩形で動いていて
/// 番号を見ないので普段は表に出ないが、[`crate::a11y`] は番号から
/// `NodeId(element_index + 1)` を作るため、**menu を開いたまま支援技術が
/// 起きていると同じ子が 2 つ並んだ `TreeUpdate` になり、accesskit が panic して
/// 窓が落ちる** (`TreeUpdate includes duplicate child`)。
///
/// 当たり領域は**手前へ**差し込む (overlay は最前面なので、押下もホバーも
/// 先に当たる)。
///
/// [#84]: https://github.com/Mutafika/sabitori/pull/84
pub(crate) fn absorb_overlay(build: &mut BuildResult, overlay: Option<BuildResult>) {
    let Some(mut ext) = overlay else { return };
    // 外付けの木の層 ([`sabitori_core::Element::layer`]) と、その中の `.overlay()` も
    // 上掛けに積む。上掛けは 1 層で描くので、層は寄せる (中身は消さない)。
    ext.flatten_layers();
    build.overlay_list.commands.extend(ext.render_list.commands);
    build.overlay_list.commands.extend(ext.overlay_list.commands);
    let mut hits = ext.hit_regions;
    for hit in &mut hits {
        hit.element_index += OVERLAY_INDEX_BASE;
        // 外付けの木は自分では手前だと知らない (別のツリーとして組まれるので
        // `use_overlay` が立たない)。畳む側で立てる — これが立っていないと
        // 「幕の下に触らせない」の判定が外付け overlay を素通りする。
        hit.overlay = true;
    }
    build.hit_regions.splice(0..0, hits);
    // 帯を掴むのも光らせるのも、この控えから探す。
    build.scroll_measures.extend(ext.scroll_measures.into_iter().map(|(id, mut m)| {
        m.elements.start += OVERLAY_INDEX_BASE;
        m.elements.end += OVERLAY_INDEX_BASE;
        (id, m)
    }));
    build.overflows.extend(ext.overflows);
    // 上掛けは上に描くので、ぼかしも後ろ (= 手前) に積む。
    build.backdrops.extend(ext.backdrops);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sabitori_core::element::{div, Px};

    fn build(root: &sabitori_core::Element) -> BuildResult {
        sabitori_core::build::build_tree(root, 400.0, 300.0)
    }

    /// 押下の判定 (`press_hit`): 無効な要素はクリックを鳴らさないが押下は吸う (下の
    /// 親が代わりに鳴らない)。意味だけの領域 (label だけ) は透過して下を押す。
    #[test]
    fn press_hit_absorbs_disabled_and_sees_through_label_only_regions() {
        let b = build(&div().w(Px(400.0)).h(Px(300.0)).id("parent").child(
            div().w(Px(100.0)).h(Px(40.0)).id("save").disabled(true),
        ));
        let hit = press_hit(&b, Point::new(10.0, 10.0)).expect("押下を受ける");
        assert_eq!(hit.id.as_deref(), Some("save"));
        assert_eq!(hit.click, None, "無効なボタンは鳴らない");

        let b = build(&div().w(Px(400.0)).h(Px(300.0)).id("row").child(
            div().w(Px(100.0)).h(Px(40.0)).label("名前"),
        ));
        let hit = press_hit(&b, Point::new(10.0, 10.0)).expect("下の行を押す");
        assert_eq!(hit.click.as_deref(), Some("row"), "label だけの領域は透過する");
    }

    /// タップでキーボードを出すのは、焦点を受ける欄 (またはその中の子) を押したとき。
    /// 欄の上に開いたポップアップの項目では出さない。
    #[test]
    fn a_tap_inside_a_focusable_field_wants_the_keyboard() {
        let field = || {
            div().w(Px(400.0)).h(Px(300.0)).id("pane").focusable().child(
                div().w(Px(400.0)).h(Px(200.0)).id("grid"),
            )
        };
        let b = build(&field());
        assert!(tap_wants_keyboard(&b, Point::new(10.0, 10.0)), "欄の中の子を押した");
        assert!(tap_wants_keyboard(&b, Point::new(10.0, 250.0)), "欄そのものを押した");

        let b = build(&div().w(Px(400.0)).h(Px(300.0)).id("button"));
        assert!(!tap_wants_keyboard(&b, Point::new(10.0, 10.0)), "ただのボタン");

        let b = build(&div().w(Px(400.0)).h(Px(300.0)).child(field()).child(
            div().w(Px(100.0)).h(Px(40.0)).id("menu-item").overlay(),
        ));
        assert!(!tap_wants_keyboard(&b, Point::new(10.0, 10.0)), "欄の上のメニュー");
    }

    /// 外付けの上掛けの木で層を上げた中身 ([`sabitori_core::Element::layer`]) と、
    /// その中の `.overlay()` も描かれる。以前は外付けの木の `render_list` だけを
    /// 積んでいたので、どちらも黙って消えていた。
    #[test]
    fn an_external_overlays_raised_and_overlay_content_is_kept() {
        use sabitori_core::render_list::RenderCommand;
        use sabitori_core::Color;
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let green = Color::new(0.0, 1.0, 0.0, 1.0);
        let blue = Color::new(0.0, 0.0, 1.0, 1.0);
        let mut base = build(&div().w(Px(400.0)).h(Px(300.0)));
        let over = build(&div().w(Px(400.0)).h(Px(300.0)).children([
            div().w(Px(10.0)).h(Px(10.0)).bg(red),
            div().w(Px(10.0)).h(Px(10.0)).bg(green).layer(1),
            div().w(Px(10.0)).h(Px(10.0)).bg(blue).overlay(),
        ]));

        absorb_overlay(&mut base, Some(over));

        let colors: Vec<Color> = base
            .overlay_list
            .commands
            .iter()
            .filter_map(|c| match c {
                RenderCommand::Rect(r) => Some(r.fill_color),
                _ => None,
            })
            .collect();
        assert_eq!(colors, vec![red, green, blue]);
    }

    /// 外付けの上掛けの木で後ろをぼかす箱 ([`sabitori_core::Element::backdrop_blur`]) も
    /// 窓に敷く。地の木の分の後ろ (= 手前) に積む。
    #[test]
    fn an_external_overlays_blurred_boxes_are_kept_after_the_bases() {
        use sabitori_core::BackdropBlur;
        let mut base = build(&div().w(Px(400.0)).h(Px(300.0)).child(
            div().w(Px(10.0)).h(Px(10.0)).backdrop_blur(BackdropBlur::Hud),
        ));
        let over = build(&div().w(Px(400.0)).h(Px(300.0)).child(
            div().w(Px(20.0)).h(Px(20.0)).backdrop_blur(BackdropBlur::Menu),
        ));

        absorb_overlay(&mut base, Some(over));

        let materials: Vec<BackdropBlur> = base.backdrops.iter().map(|r| r.material).collect();
        assert_eq!(materials, vec![BackdropBlur::Hud, BackdropBlur::Menu]);
    }

    /// ★**overlay の当たり領域は、地とぶつからない番号を持つ** ([#84])。
    ///
    /// overlay は別のツリーとして組まれるので `element_index` が 0 から振り直される。
    /// 混ぜたまま番号から id を作ると、[`crate::a11y`] が同じ子を 2 つ並べた
    /// `TreeUpdate` を作り、**accesskit が panic して窓が落ちる**
    /// (2026-09-21 に実機で: menu を開いたまま読み上げが起きていた)。
    /// 矩形で動く当たり判定と描画には出ないので、**読み上げが動いている時にしか
    /// 出ない**。
    ///
    /// [#84]: https://github.com/Mutafika/sabitori/pull/84
    #[test]
    fn an_overlays_hit_regions_do_not_reuse_the_base_trees_numbers() {
        let one = |id: &str| {
            div().w(Px(400.0)).h(Px(300.0)).child(
                sabitori_core::element::button("押す")
                    .id(id)
                    .w(Px(80.0))
                    .h(Px(32.0)),
            )
        };
        let mut base = build(&one("base"));
        let over = build(&one("menu"));

        let base_numbers: Vec<usize> =
            base.hit_regions.iter().map(|r| r.element_index).collect();
        assert!(
            over.hit_regions.iter().any(|r| base_numbers.contains(&r.element_index)),
            "前提: 組み直したツリーは同じ番号を振り直す"
        );
        let over_count = over.hit_regions.len();

        absorb_overlay(&mut base, Some(over));

        assert!(
            base.hit_regions[..over_count]
                .iter()
                .all(|r| r.element_index >= OVERLAY_INDEX_BASE),
            "overlay が手前の帯に居ない"
        );
        let mut all: Vec<usize> = base.hit_regions.iter().map(|r| r.element_index).collect();
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), n, "同じ番号が 2 つ残っている");
    }

    /// ★**メニューを開いたまま別の物を右クリックしたら、その物に届く。** 幕は窓いっぱいの
    /// 押せる領域なので、飛ばさないと右クリックは全部幕に当たる (ファイラなら、右クリック
    /// したファイルが選ばれず空白のメニューが出る)。項目の上は項目、何も無い所は `""`。
    #[test]
    fn a_right_click_looks_through_a_menu_backdrop() {
        let mut base = build(
            &div()
                .w(Px(400.0))
                .h(Px(300.0))
                .child(div().id("file").w(Px(400.0)).h(Px(100.0))),
        );
        let menu = build(
            &div()
                .id("backdrop")
                .right_click_through()
                .w(Px(400.0))
                .h(Px(300.0))
                .child(div().id("menu:open").w(Px(120.0)).h(Px(30.0))),
        );
        absorb_overlay(&mut base, Some(menu));

        assert_eq!(right_click_target(&base, 200.0, 50.0), "file", "幕に当たっている");
        assert_eq!(right_click_target(&base, 10.0, 10.0), "menu:open");
        assert_eq!(right_click_target(&base, 200.0, 200.0), "");
        assert_eq!(
            hit_id_at(&base, 200.0, 50.0).as_deref(),
            Some("backdrop"),
            "左クリックは今までどおり幕が受ける (外を押したら閉じる)"
        );
    }

    /// overlay が無ければ何も動かさない。
    #[test]
    fn no_overlay_leaves_the_build_alone() {
        let mut b = build(&div().child(div().id("box").w(Px(10.0)).h(Px(10.0))));
        let before: Vec<usize> = b.hit_regions.iter().map(|r| r.element_index).collect();

        absorb_overlay(&mut b, None);

        let after: Vec<usize> = b.hit_regions.iter().map(|r| r.element_index).collect();
        assert_eq!(before, after);
    }

    /// ホバーと cursor は独立に引く。 hoverable でない領域が cursor を主張して
    /// いれば、 ホバー対象にならなくても cursor は効く。
    ///
    /// id を付けずにつかめるだけにした要素は clickable だが hoverable ではないので、
    /// 両者が別経路であることがそのまま出る。
    #[test]
    fn cursor_is_resolved_independently_of_hover() {
        let root = div().child(
            div()
                .w(Px(100.0))
                .h(Px(50.0))
                .draggable("box")
                .cursor(Cursor::Crosshair),
        );
        let b = build(&root);
        let hit = resolve_hover(&b, 10.0, 10.0);

        assert_eq!(hit.hovered_id, None, "hoverable ではないので hover 対象ではない");
        assert_eq!(hit.cursor, Some(Cursor::Crosshair), "cursor だけは効く");
    }

    /// 押下対象は `hoverable` では絞らない — `.active()` だけを書いた要素も掴む。
    #[test]
    fn press_target_does_not_require_hoverability() {
        let root = div().child(div().id("btn").w(Px(100.0)).h(Px(50.0)));
        let b = build(&root);

        assert_eq!(hit_id_at(&b, 10.0, 10.0).as_deref(), Some("btn"));
        assert_eq!(hit_id_at(&b, 300.0, 200.0), None, "外は掴まない");
    }

    /// `Cursor` の全 variant が winit に写せること。 variant を足してここが
    /// 落ちたら、 マッピングの更新漏れ。
    #[test]
    fn every_cursor_variant_maps_to_winit() {
        use winit::window::CursorIcon;
        let pairs = [
            (Cursor::Default, CursorIcon::Default),
            (Cursor::Pointer, CursorIcon::Pointer),
            (Cursor::Text, CursorIcon::Text),
            (Cursor::Crosshair, CursorIcon::Crosshair),
            (Cursor::NotAllowed, CursorIcon::NotAllowed),
            (Cursor::ResizeEw, CursorIcon::EwResize),
            (Cursor::ResizeNs, CursorIcon::NsResize),
            (Cursor::ResizeNwse, CursorIcon::NwseResize),
            (Cursor::ResizeNesw, CursorIcon::NeswResize),
        ];
        for (from, to) in pairs {
            assert_eq!(winit_cursor(from), to, "{from:?} のマッピングが違う");
        }
    }

    /// 同じ cursor を続けて送っても、 OS へは 1 回しか行かない。
    #[test]
    fn repeated_cursors_are_deduped() {
        let mut last = None;
        apply_cursor(None, &mut last, Some(Cursor::Text));
        assert_eq!(last, Some(Cursor::Text));
        // 2 回目は素通り (window が None なので副作用は観測できないが、
        // last が書き換わらないことで dedup の分岐を通ったと分かる)。
        apply_cursor(None, &mut last, Some(Cursor::Text));
        assert_eq!(last, Some(Cursor::Text));
        // None は既定の矢印として扱う。
        apply_cursor(None, &mut last, None);
        assert_eq!(last, Some(Cursor::Default));
    }

    /// ドラッグ中はポインタが要素の上に無くてもキャプチャする。
    #[test]
    fn an_active_drag_captures_the_pointer() {
        let b = build(&div());
        assert!(!ui_capture(Some(&b), 5.0, 5.0, false, false).wants_pointer);
        assert!(ui_capture(Some(&b), 5.0, 5.0, true, false).wants_pointer);
        assert!(ui_capture(None, 5.0, 5.0, false, true).wants_keyboard);
    }

    /// 進める側 ([`advance_animators`]) と名乗る側 ([`animators_running`]) は
    /// 表裏でなければならない。 進めているのに名乗らないものが 1 つでもあると、
    /// lazy_render がそのアニメーションの**途中で**ループを park して、
    /// 出かかった姿のまま固まる — #53 で presence に実際に起きたのがこれ。
    ///
    /// 「動かしたら名乗る」「時間を進め切ったら名乗らなくなる」の両方を見る。
    /// 片方だけだと、 常に `true` を返す実装がテストを通ってしまう。
    #[test]
    fn a_running_animator_is_named_until_it_settles() {
        let mut scroll = std::collections::HashMap::new();
        let mut sv = sabitori_widgets::ScrollView::new(100.0, 1000.0);
        sv.smooth_scroll_to(400.0);
        scroll.insert("list".to_string(), sv);
        let mut tooltip = sabitori_widgets::TooltipState::new();
        let mut drag = sabitori_widgets::DragManager::new();
        let mut style = sabitori_widgets::StyleAnimator::new();
        let mut presence = sabitori_widgets::PresenceAnimator::new();

        assert!(
            animators_running(&scroll, &tooltip, &drag, &style, &presence),
            "ばねの目標を置いた直後は動いている"
        );

        // 8ms (既定の刻み) を 600 回 = 4.8 秒。 ばねが落ち着くには十分。
        for _ in 0..600 {
            advance_animators(&mut scroll, &mut tooltip, &mut drag, &mut style, &mut presence, 0.008);
        }

        assert!(
            (scroll["list"].scroll_y.value() - 400.0).abs() < 1.0,
            "進めた結果、目標に着いていること (advance_animators が実際に回している)"
        );
        assert!(
            !animators_running(&scroll, &tooltip, &drag, &style, &presence),
            "着いたら名乗るのをやめる — やめないと lazy_render が永久に park できない"
        );
    }

    /// 何も起きていない束は最初から静か。 これが `true` を返すと、
    /// lazy_render が一度も park できず既定が意味を失う。
    #[test]
    fn an_untouched_set_of_animators_is_quiet() {
        let scroll = std::collections::HashMap::new();
        let tooltip = sabitori_widgets::TooltipState::new();
        let drag = sabitori_widgets::DragManager::new();
        let style = sabitori_widgets::StyleAnimator::new();
        let presence = sabitori_widgets::PresenceAnimator::new();
        assert!(!animators_running(&scroll, &tooltip, &drag, &style, &presence));
    }
}

/// 入力イベントをアプリへ配る唯一の口。 消費されたら `true`。
///
/// 順序は **フォーカス中の要素が先、アプリ全体があと**。 フォーカス中の要素が
/// [`DeclarativeApp::on_focused_input`] で消費すれば、 [`DeclarativeApp::on_input`]
/// には流さない (テキスト欄に打った文字がアプリ全体のキーバインドにも当たる、
/// といった二重処理を防ぐ)。
///
/// この分岐は 2 ランタイムの キー / 文字 / IME の各経路に散らばっていて、
/// 実際 scene_app の IME だけ `on_input` へのフォールバックが無く、 フォーカスが
/// 無いと変換中の文字がどこにも届かなかった (issue #22)。 1 箇所に寄せてある。
///
/// Tab / Escape のような「フォーカス操作そのもの」は `focused_id` に `None` を
/// 渡して呼ぶこと — フィールドが食べてしまうと移動できなくなる。
pub(crate) fn dispatch<A: DeclarativeApp>(
    app: &mut A,
    focused_id: Option<&str>,
    event: &InputEvent,
) -> bool {
    let handled_by_focus = match focused_id {
        Some(id) => app.on_focused_input(id, event),
        None => false,
    };
    handled_by_focus || app.on_input(event)
}

/// 掴めるスクロールバー（`.scrollbar_grab`）の状態。
///
/// **2 ランタイムが同じ手順を踏まなければならない所**なので、状態も判断もここに
/// 1 つだけ置く（[`absorb_overlay`] と同じ理由 ── 2 つ在ると片方が忘れられる）。
/// 窓は押し・動き・離しをそのまま渡し、`true` が返った時だけ「帯が食った」と
/// 思えばいい。
#[derive(Default)]
pub(crate) struct Bars {
    grab: Option<crate::scroll_sync::BarGrab>,
    hover: Option<String>,
}

impl Bars {
    /// 掴んでいる面の id（色を塗るのに要る）。
    pub(crate) fn held(&self) -> Option<&str> {
        self.grab.as_ref().map(|g| g.id.as_str())
    }

    /// 指が乗っている面の id。
    pub(crate) fn hover(&self) -> Option<&str> {
        self.hover.as_deref()
    }

    /// 押し。掴んだら `true`（押しはそこで終わり、下へ渡さない）。
    ///
    /// **光っている帯を掴む** ── 選ぶのは [`BuildResult::scroll_bar_id_at`] で、指が
    /// 乗ったときと同じ。手前に menu などが開いていればそちらに譲る。
    pub(crate) fn press(
        &mut self,
        build: Option<&BuildResult>,
        states: &mut HashMap<String, ScrollView>,
        x: f32,
        y: f32,
    ) -> bool {
        let Some(build) = build else { return false };
        let Some(id) = build.scroll_bar_id_at(x, y) else { return false };
        let Some(bar) = build.scroll_bars().into_iter().find(|b| b.id == id) else {
            return false;
        };
        let scroll = states.get(&bar.id).map(|sv| sv.scroll_y.value()).unwrap_or(0.0);
        let grab = crate::scroll_sync::grab_bar(&bar, y, scroll);
        slide(states, &grab.id, grab.scroll_at(y));
        self.grab = Some(grab);
        true
    }

    /// 指の動き。掴んでいる間は `true`（hover もドラッグも選択も動かさない ──
    /// 掴んだまま中身の上を横切るので、渡すと下の物が反応する）。
    ///
    /// 掴んでいない時は、帯に乗ったかどうかだけ見る。**変わった時だけ `true`**
    /// を第2要素で返す ── 窓は `lazy_render` なので、頼まないと指が乗っても
    /// 帯は暗いままになる。
    pub(crate) fn moved(
        &mut self,
        build: Option<&BuildResult>,
        states: &mut HashMap<String, ScrollView>,
        x: f32,
        y: f32,
    ) -> (bool, bool) {
        if let Some(grab) = self.grab.clone() {
            slide(states, &grab.id, grab.scroll_at(y));
            return (true, true);
        }
        // **確保しない引き方**を使う ── ここは指が動くたびに通る。`scroll_bars()`
        // で Vec を組むと 1 移動につき面の数だけ `String` を作ることになる。
        let on = build.and_then(|b| b.scroll_bar_id_at(x, y));
        let changed = self.hover.as_deref() != on;
        if changed {
            // 変わった時だけ文字列を起こす。
            self.hover = on.map(str::to_owned);
        }
        (false, changed)
    }

    /// 離し。掴んでいたなら `true`（**押しを食った以上、離しも食う**）。
    pub(crate) fn release(&mut self) -> bool {
        self.grab.take().is_some()
    }
}

/// 掴んでいる帯を指の所へ。**ばねを待たずに置く** ── 摘まんだ物が指から遅れて
/// 付いてくるのは「掴んでいる」ではない。
fn slide(states: &mut HashMap<String, ScrollView>, id: &str, to: f32) {
    if let Some(sv) = states.get_mut(id) {
        // 端の外へは出さない。中身が縮んだ直後だけ外へ出る（#83 と同じ形）。
        let max = (sv.content_height - sv.viewport_height).max(0.0);
        sv.scroll_y.set_immediate(to.clamp(0.0, max));
    }
}

/// IME を有効にする (native)。macOS では入力モード切替の取りこぼし対策
/// ([`crate::macos_ime`]) もここで仕込むので、`set_ime_allowed(true)` を直接呼ばずにこれを使う。
/// web の IME は隠し textarea の橋渡し (`web_ime`) が受けるので使わない。
/// Android は「IME を許す」がソフトキーボードを出すことなので、焦点に合わせて
/// 出し入れする側 (`about_to_wait`) に任せる。
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub(crate) fn enable_ime(window: &winit::window::Window) {
    window.set_ime_allowed(true);
    #[cfg(target_os = "macos")]
    crate::macos_ime::install_mode_resync();
}
