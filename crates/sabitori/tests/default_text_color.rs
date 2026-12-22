//! 色を書いていない文字とボタンは、下の地で読めるテーマの色になる。
//!
//! 白で固定だったころは、明るいテーマで `text("…")` や `button("削除")` が白い地に白で
//! 描かれ、見えなかった。コンパイルも実行も通るので、画面を見るまで気づかない。

use sabitori::render_list::{RenderCommand, RenderList};
use sabitori::testing::Harness;
use sabitori::*;

type View = fn(&ViewContext) -> Element;

struct App {
    theme: AppTheme,
    view: View,
    overlay: Option<View>,
}

impl DeclarativeApp for App {
    fn theme(&self) -> AppTheme {
        self.theme.clone()
    }
    fn view(&self, ctx: &ViewContext) -> Element {
        div().w(Px(ctx.width)).h(Px(ctx.height)).flex_col().child((self.view)(ctx))
    }
    fn overlay_view(&self, ctx: &ViewContext) -> Option<Element> {
        self.overlay.map(|view| view(ctx))
    }
}

fn harness(theme: AppTheme, view: View) -> Harness<App> {
    let mut h = Harness::new(App { theme, view, overlay: None }, 400.0, 300.0);
    h.frame();
    h
}

/// `needle` を描く命令の文字の色。
fn drawn_color(h: &Harness<App>, needle: &str) -> Color {
    let build = h.build();
    let lists: Vec<&RenderList> = [&build.render_list, &build.overlay_list]
        .into_iter()
        .chain(build.layer_lists.iter().map(|(_, list)| list))
        .collect();
    lists
        .iter()
        .flat_map(|list| &list.commands)
        .find_map(|c| match c {
            RenderCommand::Text(t) if t.content.contains(needle) => Some(t.color),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{needle:?} が描かれていない"))
}

#[test]
fn text_and_buttons_without_a_color_follow_the_theme() {
    for theme in [AppTheme::light(), AppTheme::default(), AppTheme::nord()] {
        let h = harness(theme.clone(), |_| div().flex_col().children([text("本文"), button("削除").id("del")]));
        assert_eq!(drawn_color(&h, "本文"), theme.text_primary);
        assert_eq!(drawn_color(&h, "削除"), theme.text_primary);
    }
}

/// 白を選んで書いたなら白のまま。「書いていない」と区別できていること。
#[test]
fn a_color_the_app_wrote_is_left_alone() {
    let h = harness(AppTheme::light(), |_| {
        div().flex_col().children([text("白").color(Color::WHITE), button("赤").id("r").color(Color::from_hex("#d13438"))])
    });
    assert_eq!(drawn_color(&h, "白"), Color::WHITE);
    assert_eq!(drawn_color(&h, "赤"), Color::from_hex("#d13438"));
}

/// テーマの文字色は地の `bg` に合わせた色なので、塗ったボタンの上では読めないことがある。
/// 明るいテーマの青いボタンが黒い字になったりしない。
#[test]
fn a_label_on_an_accent_button_stays_white() {
    let h = harness(AppTheme::light(), |ctx| button("保存").id("save").accent(ctx.theme.primary));
    assert_eq!(drawn_color(&h, "保存"), Color::WHITE);
}

/// ダイアログの中身は `overlay_view` で書くことが多い。地の木と別に組まれるので、別に確かめる。
#[test]
fn overlays_follow_the_theme_too() {
    let app = App {
        theme: AppTheme::light(),
        view: |_| div(),
        overlay: Some(|ctx| div().p_px(20.0).bg(ctx.theme.surface).child(text("消しますか?"))),
    };
    let mut h = Harness::new(app, 400.0, 300.0);
    h.frame();
    assert_eq!(drawn_color(&h, "消しますか"), AppTheme::light().text_primary);
}

/// 色を書いていなくても、ホバーで変える色は効く。
#[test]
fn a_hover_color_still_wins() {
    let mut h = harness(AppTheme::light(), |_| {
        text("リンク").id("link").hover(|s| s.color(Color::from_hex("#2f6fed")))
    });
    assert_eq!(drawn_color(&h, "リンク"), AppTheme::light().text_primary);
    let r = h.rect_of("link").unwrap();
    h.move_to(r.origin.x + 2.0, r.origin.y + 2.0);
    h.frame();
    assert_eq!(drawn_color(&h, "リンク"), Color::from_hex("#2f6fed"));
}
