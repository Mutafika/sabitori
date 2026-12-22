//! 書き間違いのうち、**コンパイルも実行も通って何も起きない**ものを、debug ビルドで知らせる。
//!
//! 拾うのは 3 つ。どれも画面は正しく描かれ、パニックもしない:
//!
//! - `.click(ctx, id, |x: &mut X| ..)` の `X` が、動いているアプリの型と違う。押しても
//!   何も起きない ([`ViewChecks`] が処理を結ぶ時点で突き合わせる)
//! - 同じ id の要素が 2 つある。ランタイムは要素を id で見分けるので、どちらを押しても
//!   後に書いた方の `.click` が鳴り、ホバーの見た目やスクロールの位置は混ざる
//! - id の無い要素に、id で見分ける印 (`.hover` など) を付けている。指が乗ったことを
//!   言い当てる名前が無いので、何も変わらない
//!
//! **押すまで待たず、画面を組んだ時点で**言う。同じ間違いはログに 1 回だけ出す。
//! テストからは [`crate::testing::Harness::mistakes`] で読む。
//!
//! release ビルドでは何もしない ([`crate::overflow_debug`] と同じ)。

use std::collections::HashSet;

use sabitori_core::build::path_segment;
use sabitori_core::element::{ElementKind, StateStyle};
use sabitori_core::{Element, ViewChecks};

/// 控える上限。行ごとに id の違う一覧がまるごと間違っていると、行の数だけ出る。
const MAX: usize = 100;

#[derive(Default)]
pub(crate) struct MistakeLog {
    /// 見つけた順。同じものは 1 回だけ載る。
    found: Vec<String>,
    /// 重複を報告した id。居場所は並べ替えや窓の幅で変わるので、id で覚える。
    duplicated: HashSet<String>,
    /// 「id が無いので…」と言ったこと。一覧の行に書くと行の数だけあるので、種類ごとに 1 回。
    unnamed: HashSet<&'static str>,
}

impl MistakeLog {
    /// `view()` に渡す見張り。
    pub(crate) fn checks<A: 'static>() -> ViewChecks {
        if cfg!(debug_assertions) { ViewChecks::for_app::<A>() } else { ViewChecks::default() }
    }

    /// 1 枚ぶん組み終えた所で呼ぶ。`trees` は、いっしょに画面に出る木 (地が先頭、残りは重ね物)。
    pub(crate) fn note(&mut self, checks: &ViewChecks, trees: &[&Element]) {
        if !cfg!(debug_assertions) {
            return;
        }
        for mistake in checks.take() {
            self.add(mistake);
        }
        for id in duplicate_ids(trees) {
            if self.duplicated.contains(id) || self.found.len() >= MAX {
                continue;
            }
            self.duplicated.insert(id.to_owned());
            let places = places(trees, &|el| el.id.as_deref() == Some(id));
            let places = places.iter().take(2).map(String::as_str).collect::<Vec<_>>().join(" と ");
            self.add(format!(
                "id {id:?} の要素が 2 つある ({places})。要素は id で見分けるので、どちらを\
                 押しても後に書いた方の `.click` が鳴り、ホバーやスクロールも混ざる。\
                 id を分けること"
            ));
        }
        let mut new = Vec::new();
        for tree in trees {
            each(tree, &mut |el| {
                new.extend(needs_id(el).filter(|what| self.unnamed.insert(*what)));
            });
        }
        for what in new {
            let places = places(trees, &|el| needs_id(el).any(|w| w == what));
            let more = if places.len() > 3 { format!(" ほか {} か所", places.len() - 3) } else { String::new() };
            let shown = places.iter().take(3).map(String::as_str).collect::<Vec<_>>().join(" と ");
            self.add(format!(
                "id が無いので{what} ({shown}{more})。要素は id で見分ける。`.id(..)` か \
                 `.click(ctx, id, ..)` を付けること"
            ));
        }
    }

    /// 見つけたもの全部。
    pub(crate) fn found(&self) -> &[String] {
        &self.found
    }

    fn add(&mut self, mistake: String) {
        if self.found.len() < MAX && !self.found.contains(&mistake) {
            log::warn!("{mistake}");
            self.found.push(mistake);
        }
    }
}

/// 2 回以上使われている id。
///
/// 隠した要素 (`.hidden()`) は数えない。幅ごとに 2 通り書いて片方を隠す書き方では、
/// 両方が同じ id を名乗るのが普通で、画面に出るのは片方だけ。空の id も数えない
/// (「押せない間は id を外す」のに `""` を入れる書き方がある)。
fn duplicate_ids<'e>(trees: &[&'e Element]) -> Vec<&'e str> {
    let (mut seen, mut twice) = (HashSet::new(), Vec::new());
    for tree in trees {
        each(tree, &mut |el| {
            if let Some(id) = el.id.as_deref().filter(|id| !id.is_empty())
                && !seen.insert(id)
            {
                twice.push(id);
            }
        });
    }
    twice
}

/// id が無いので、書いたのに起きないこと。
///
/// `.id("")` は数えない ([`duplicate_ids`] と同じく、わざと外している書き方)。無効な要素も、
/// もともと反応しないので数えない。
fn needs_id(el: &Element) -> impl Iterator<Item = &'static str> {
    let button = matches!(el.kind, ElementKind::Button { .. });
    // `button()` は自分で塗りを持つ (`theme_tint`)。アプリが書いた物だけを数える。
    let written = |s: &Option<Box<StateStyle>>| s.as_ref().is_some_and(|s| !(button && s.theme_tint));
    let applies = el.id.is_none() && !el.disabled;
    [
        (written(&el.hover_style), " `.hover(..)` が効かない"),
        (written(&el.active_style), " `.active(..)` が効かない"),
        (button && el.drag_data.is_none(), " `button(..)` を押しても何も起きない"),
        (el.focusable, " `.focusable()` が効かない"),
        (el.drop_zone, " `.droppable()` に落としても知らせが来ない"),
        (el.animate_presence, " `.animate_presence()` が効かない"),
        (el.window_action.is_some(), " `.window_action(..)` が効かない"),
    ]
    .into_iter()
    .filter_map(move |(on, what)| (applies && on).then_some(what))
}

/// 画面に出る要素を順に見る (隠した要素とその中は飛ばす)。
fn each<'e>(el: &'e Element, visit: &mut dyn FnMut(&'e Element)) {
    if el.style.hidden {
        return;
    }
    visit(el);
    for child in &el.children {
        each(child, visit);
    }
}

/// `wanted` な要素の居場所。
///
/// 同じ親の下に並ぶ同じ id は経路まで同じになるので、最後の段に兄弟の中での番号を添える。
fn places(trees: &[&Element], wanted: &dyn Fn(&Element) -> bool) -> Vec<String> {
    fn walk(
        el: &Element,
        index: usize,
        wanted: &dyn Fn(&Element) -> bool,
        above: &mut Vec<String>,
        out: &mut Vec<String>,
    ) {
        if el.style.hidden {
            return;
        }
        let here = path_segment(el, index);
        if wanted(el) {
            let last = el.id.as_ref().map_or_else(|| here.clone(), |id| format!("#{id}[{index}]"));
            out.push([above.as_slice(), &[last]].concat().join(" > "));
        }
        above.push(here);
        for (i, child) in el.children.iter().enumerate() {
            walk(child, i, wanted, above, out);
        }
        above.pop();
    }
    let mut out = Vec::new();
    for (i, tree) in trees.iter().enumerate() {
        let mut above = if i == 0 { Vec::new() } else { vec!["重ね物".to_owned()] };
        walk(tree, 0, wanted, &mut above, &mut out);
    }
    out
}
