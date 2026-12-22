//! コンパイルは通るのに何も起きない書き間違いが、**押す前に**分かること。
//!
//! 見つけるのは debug ビルドだけなので、`cargo test --release` では走らせない。
#![cfg(debug_assertions)]

use sabitori::testing::Harness;
use sabitori::*;

struct App {
    view: fn(&App, &ViewContext) -> Element,
    overlay: Option<fn(&ViewContext) -> Element>,
    saved: u32,
}

/// アプリの一部だけを触る処理を書こうとして、引数に書いてしまいがちな型。
struct Settings {
    dark: bool,
}

impl App {
    fn new(view: fn(&App, &ViewContext) -> Element) -> Self {
        App { view, overlay: None, saved: 0 }
    }
}

impl DeclarativeApp for App {
    fn view(&self, ctx: &ViewContext) -> Element {
        div().w(Px(ctx.width)).h(Px(ctx.height)).flex_col().child((self.view)(self, ctx))
    }
    fn overlay_view(&self, ctx: &ViewContext) -> Option<Element> {
        self.overlay.map(|view| view(ctx))
    }
    fn drag_ghost(&self, ctx: &ViewContext) -> Option<Element> {
        ctx.drag.as_ref().map(|_| draggable_row())
    }
}

fn box_() -> Element {
    div().w(Px(100.0)).h(Px(40.0))
}

fn draggable_row() -> Element {
    box_().id("row-1").draggable("row-1")
}

fn framed(app: App) -> Harness<App> {
    let mut h = Harness::new(app, 800.0, 600.0);
    h.frame();
    h
}

#[test]
fn a_click_handler_for_another_type_is_reported_before_it_is_clicked() {
    let h = framed(App::new(|_, ctx| {
        div().children([
            box_().click(ctx, "dark", |s: &mut Settings| s.dark = true),
            box_().click(ctx, "save", |a: &mut App| a.saved += 1),
        ])
    }));
    let [mistake] = h.mistakes() else { panic!("1 件だけのはず: {:#?}", h.mistakes()) };
    assert!(mistake.contains("\"dark\""), "どの要素か: {mistake}");
    assert!(mistake.contains("Settings") && mistake.contains("::App"), "両方の型: {mistake}");
}

/// 上を押しても下の処理が鳴る。画面を何枚描いても、言うのは 1 回。
#[test]
fn two_elements_sharing_an_id_are_reported_once() {
    let mut h = framed(App::new(|_, ctx| {
        div().flex_col().children([
            box_().click(ctx, "del", |a: &mut App| a.saved += 1),
            div().child(box_().click(ctx, "del", |a: &mut App| a.saved += 10)),
        ])
    }));
    h.frame();
    h.frame();
    let [mistake] = h.mistakes() else { panic!("1 件だけのはず: {:#?}", h.mistakes()) };
    assert!(mistake.contains("#del[0]") && mistake.contains("div[1] > #del[0]"), "2 つの居場所: {mistake}");
}

#[test]
fn an_overlay_sharing_an_id_with_the_page_is_reported() {
    let mut app = App::new(|_, _| box_().id("close"));
    app.overlay = Some(|_| div().child(box_().id("close")));
    let h = framed(app);
    let [mistake] = h.mistakes() else { panic!("1 件だけのはず: {:#?}", h.mistakes()) };
    assert!(mistake.contains("重ね物 > div[0] > #close[0]"), "どちらの木か: {mistake}");
}

/// 幅ごとに 2 通り書いて片方を隠すのは、ふつうの書き方。同じ id でも画面に出るのは片方だけ。
#[test]
fn a_hidden_twin_is_not_a_mistake() {
    let h = framed(App::new(|_, _| {
        div().children([
            box_().id("menu").at(SizeClass::Compact, |e| e.hidden()),
            box_().id("menu").hidden().at(SizeClass::Compact, |e| e.shown()),
        ])
    }));
    assert!(h.mistakes().is_empty(), "{:#?}", h.mistakes());
}

/// つかんだ行をそのままドラッグの絵に使うと、同じ id がもう 1 つ描かれる。それは間違いではない。
#[test]
fn a_drag_ghost_drawn_from_the_same_row_is_not_a_mistake() {
    let mut h = framed(App::new(|_, _| draggable_row()));
    h.press_at(20.0, 20.0);
    h.move_to(80.0, 90.0);
    h.frame();
    assert!(h.dragging(), "つかめている前提");
    assert!(h.mistakes().is_empty(), "{:#?}", h.mistakes());
}

/// 部品が自分の中で同じ id を 2 度使っていると、使う側には直しようのない警告になる。
#[test]
fn the_built_in_widgets_report_nothing() {
    struct Page {
        name: TextInputState,
        memo: TextInputState,
        files: TableState,
        split: SplitPaneState,
        nav: NavFrameState,
    }
    impl DeclarativeApp for Page {
        fn view(&self, ctx: &ViewContext) -> Element {
            let field = TextInputStyle::from_theme(&ctx.theme);
            let (t, a, b) = (ctx.theme.text_primary, ctx.theme.primary, ctx.theme.border);
            let form = div().flex_col().children([
                text_input(ctx, "name", &self.name, &field),
                text_area(ctx, "memo", &self.memo, &field, 3),
                checkbox("agree", "同意", true, t, a, b),
                radio("r1", "はい", true, t, a, b),
                slider("vol", 0.5, 120.0, b, a, t),
                segment_control("seg", &["低", "中", "高"], 1, None, b, a, t, t),
                button("保存").click(ctx, "save", |_: &mut Page| {}),
            ]);
            let list = table(ctx, "files", &self.files, &TableStyle::from_theme(&ctx.theme));
            let split = SplitPaneStyle::from_theme(&ctx.theme);
            let body = split_pane(ctx, "split", &self.split, &split, form, list);
            let nav = NavFrameStyle::from_theme(&ctx.theme);
            let groups = [NavGroup::new("全体").item(NavItem::new("home", "ホーム")).item(NavItem::new("log", "記録"))];
            nav_frame(ctx, "nav", &self.nav, &nav, &groups, "home", |_: &mut Page, _| {}, body)
        }
    }
    // サイドバー / 細い列 / 引き出し。
    for width in [1200.0, 760.0, 390.0] {
        let mut files = TableState::new(vec![TableColumn::flex("名前"), TableColumn::fixed("状態", 80.0)]);
        files.set_rows((0..20).map(|i| vec![Cell::text(format!("{i}")), Cell::text("済")]).collect());
        let page = Page {
            name: TextInputState::new("名前"),
            memo: TextInputState::new("メモ"),
            files,
            split: SplitPaneState::default(),
            nav: NavFrameState::default(),
        };
        let mut h = Harness::new(page, width, 700.0);
        h.settle();
        h.app().nav.open_drawer(); // 引き出しの幅でだけ出る
        h.settle();
        assert!(h.mistakes().is_empty(), "幅 {width}: {:#?}", h.mistakes());
    }
}
