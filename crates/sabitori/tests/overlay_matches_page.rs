//! `overlay_view` に置いた物が、`view` に置いた物と**同じに反応する**こと。
//!
//! 重ね物は地とは別に組む木で、以前は見た目を当てる手順の半分しか通っていなかった。
//! `.hover` / `.active` / 無効の薄さ / `.animate_presence` のどれを書いても描けはするので、
//! 触ってみるまで気づけなかった。

use sabitori::render_list::RenderCommand;
use sabitori::testing::Harness;
use sabitori::*;

type View = fn(&ViewContext) -> Element;

#[derive(Default)]
struct App {
    page: Option<View>,
    /// 地の木の中で `.overlay()` を付けて浮かせる (`modal` などの組み込み部品と同じ形)。
    floating: Option<View>,
    overlay: Option<View>,
}

impl DeclarativeApp for App {
    /// ランタイムが重ね物を包むのと同じ、窓いっぱいの箱に入れる (置き場所を揃えるため)。
    fn view(&self, ctx: &ViewContext) -> Element {
        div()
            .w(Px(ctx.width))
            .h(Px(ctx.height))
            .children(self.page.map(|view| view(ctx)))
            .children(self.floating.map(|view| view(ctx).overlay()))
    }
    fn overlay_view(&self, ctx: &ViewContext) -> Option<Element> {
        self.overlay.map(|view| view(ctx))
    }
}

fn harness(app: App) -> Harness<App> {
    let mut h = Harness::new(app, 400.0, 300.0);
    h.frame();
    h
}

/// 同じ物を、地・`.overlay()`・`overlay_view` のそれぞれに置いた 3 枚。
fn placed(item: View) -> [(&'static str, Harness<App>); 3] {
    [
        ("地", harness(App { page: Some(item), ..App::default() })),
        (".overlay()", harness(App { floating: Some(item), ..App::default() })),
        ("overlay_view", harness(App { overlay: Some(item), ..App::default() })),
    ]
}

/// 描いた四角と文字。切り抜きの出入りは木の外側の形で変わるので見ない。
fn drawn(h: &Harness<App>) -> Vec<String> {
    let build = h.build();
    [&build.render_list, &build.overlay_list]
        .into_iter()
        .flat_map(|list| &list.commands)
        .filter(|c| matches!(c, RenderCommand::Rect(_) | RenderCommand::Text(_)))
        .map(|c| format!("{c:?}"))
        .collect()
}

/// どこに置いても、`act` をすると絵が変わり、しかも地に置いたときと同じになること。
/// (置き場所で伸び縮みしないよう、`item` には大きさを書く。)
#[track_caller]
fn reacts_alike(what: &str, item: View, act: fn(&mut Harness<App>)) {
    let mut page = None;
    for (place, mut h) in placed(item) {
        let before = drawn(&h);
        act(&mut h);
        let after = drawn(&h);
        assert_ne!(before, after, "{what}: {place} では何も変わっていない");
        assert_eq!(page.get_or_insert_with(|| after.clone()), &after, "{what}: 地と {place} で違う");
    }
}

fn point_at(h: &mut Harness<App>) {
    h.move_to(20.0, 20.0);
    h.settle();
}

fn hold(h: &mut Harness<App>) {
    point_at(h);
    h.press_at(20.0, 20.0);
    h.settle();
}

#[test]
fn hover_and_press_look_the_same_in_an_overlay() {
    let card: View = |_| {
        div().id("card").w(Px(100.0)).h(Px(40.0)).bg(Color::from_hex("#202020"))
            .hover(|s| s.bg(Color::from_hex("#404040")))
            .active(|s| s.scale(0.9))
            .child(text("札"))
    };
    reacts_alike(".hover", card, point_at);
    reacts_alike(".active", card, hold);
}

/// `button()` の塗りはテーマから来て、ばねで動く。
#[test]
fn a_plain_button_lights_up_in_an_overlay() {
    let save: View = |_| div().w(Px(80.0)).h(Px(40.0)).child(button("保存").id("save"));
    reacts_alike("button() に乗る", save, point_at);
    reacts_alike("button() を押す", save, hold);
}

#[test]
fn a_scrollbar_lights_up_and_can_be_dragged_in_an_overlay() {
    let list: View = |_| {
        div().scroll("list").flex_col().w(Px(200.0)).h(Px(100.0))
            .scrollbar(Color::from_hex("#404040"))
            .scrollbar_grab(14.0)
            .scrollbar_lit(Color::from_hex("#808080"), Color::from_hex("#c0c0c0"))
            .children((0..50).map(|i| {
                div().id(format!("row{i}")).h(Px(20.0)).shrink(0.0).child(text(format!("{i}")))
            }).collect::<Vec<_>>())
    };
    reacts_alike("帯に乗る", list, |h| {
        h.move_to(196.0, 5.0);
        h.settle();
    });
    reacts_alike("帯を引く", list, |h| {
        h.press_at(196.0, 5.0);
        h.move_to(196.0, 60.0);
        h.settle();
        assert!(h.scroll_y("list").unwrap() > 100.0);
    });
}

#[test]
fn a_disabled_button_is_dimmed_in_an_overlay() {
    let off = placed(|_| div().child(button("保存").id("save").disabled(true)));
    let on = placed(|_| div().child(button("保存").id("save")));
    for ((place, off), (_, on)) in off.iter().zip(&on) {
        assert_ne!(drawn(off), drawn(on), "{place}: 無効だと薄くなる");
    }
}

#[test]
fn presence_animates_in_an_overlay() {
    fn card(id: &str) -> Element {
        div().id(id).w(Px(100.0)).h(Px(40.0)).bg(Color::from_hex("#202020"))
            .animate_presence()
            .child(text("札"))
    }
    reacts_alike(".animate_presence", |_| card("toast"), |h| {
        h.settle();
    });

    // 重ね物だけを見て「地の札は居なくなった」と決めないこと。
    let mut h = harness(App { page: Some(|_| card("page")), ..App::default() });
    h.settle();
    let page = drawn(&h);
    h.app_mut().overlay = Some(|_| card("toast"));
    for _ in 0..5 {
        h.tick(1.0 / 60.0);
        h.frame();
    }
    assert!(drawn(&h).starts_with(&page), "重ね物が出たら地の札が褪せた");
}

/// 閉じる瞬間、押したボタンは「乗っていて、押されている」色をしている。次に開いたとき、
/// その色で出てきて褪せていくことが無いこと。
#[test]
fn a_reopened_dialog_does_not_remember_the_press_that_closed_it() {
    let dialog: View = |_| div().child(button("閉じる").id("close"));
    let mut h = harness(App { overlay: Some(dialog), ..App::default() });
    let fresh = drawn(&h);
    hold(&mut h);
    assert_ne!(drawn(&h), fresh);

    h.app_mut().overlay = None;
    h.release();
    h.move_to(390.0, 290.0);
    h.frame();
    h.app_mut().overlay = Some(dialog);
    h.frame();
    assert_eq!(drawn(&h), fresh);
}
