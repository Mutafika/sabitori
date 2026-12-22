//! 書き間違いのうち、**コンパイルも実行も通って何も起きない**ものを、debug ビルドで知らせる。
//!
//! 拾うのは 2 つ。どちらも画面は正しく描かれ、パニックもしない:
//!
//! - `.click(ctx, id, |x: &mut X| ..)` の `X` が、動いているアプリの型と違う。押しても
//!   何も起きない ([`ViewChecks`] が処理を結ぶ時点で突き合わせる)
//! - 同じ id の要素が 2 つある。ランタイムは要素を id で見分けるので、どちらを押しても
//!   後に書いた方の `.click` が鳴り、ホバーの見た目やスクロールの位置は混ざる
//!
//! **押すまで待たず、画面を組んだ時点で**言う。同じ間違いはログに 1 回だけ出す。
//! テストからは [`crate::testing::Harness::mistakes`] で読む。
//!
//! release ビルドでは何もしない ([`crate::overflow_debug`] と同じ)。

use std::collections::HashSet;

use sabitori_core::build::path_segment;
use sabitori_core::{Element, ViewChecks};

/// 控える上限。行ごとに id の違う一覧がまるごと間違っていると、行の数だけ出る。
const MAX: usize = 100;

#[derive(Default)]
pub(crate) struct MistakeLog {
    /// 見つけた順。同じものは 1 回だけ載る。
    found: Vec<String>,
    /// 重複を報告した id。居場所は並べ替えや窓の幅で変わるので、id で覚える。
    duplicated: HashSet<String>,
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
            let places = places(trees, id).join(" と ");
            self.add(format!(
                "id {id:?} の要素が 2 つある ({places})。要素は id で見分けるので、どちらを\
                 押しても後に書いた方の `.click` が鳴り、ホバーやスクロールも混ざる。\
                 id を分けること"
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
    fn walk<'e>(el: &'e Element, seen: &mut HashSet<&'e str>, twice: &mut Vec<&'e str>) {
        if el.style.hidden {
            return;
        }
        if let Some(id) = el.id.as_deref().filter(|id| !id.is_empty())
            && !seen.insert(id)
        {
            twice.push(id);
        }
        for child in &el.children {
            walk(child, seen, twice);
        }
    }
    let (mut seen, mut twice) = (HashSet::new(), Vec::new());
    for tree in trees {
        walk(tree, &mut seen, &mut twice);
    }
    twice
}

/// `id` を名乗る要素の居場所を、先頭から 2 つ。
///
/// 同じ親の下に並んでいると経路が同じになるので、最後の段に兄弟の中での番号を添える。
fn places(trees: &[&Element], id: &str) -> Vec<String> {
    fn walk(el: &Element, index: usize, id: &str, above: &mut Vec<String>, out: &mut Vec<String>) {
        if el.style.hidden || out.len() >= 2 {
            return;
        }
        if el.id.as_deref() == Some(id) {
            above.push(format!("#{id}[{index}]"));
            out.push(above.join(" > "));
            above.pop();
        }
        above.push(path_segment(el, index));
        for (i, child) in el.children.iter().enumerate() {
            walk(child, i, id, above, out);
        }
        above.pop();
    }
    let mut out = Vec::new();
    for (i, tree) in trees.iter().enumerate() {
        let mut above = if i == 0 { Vec::new() } else { vec!["重ね物".to_owned()] };
        walk(tree, 0, id, &mut above, &mut out);
    }
    out.truncate(2);
    out
}
