//! 書き間違いのうち、**コンパイルは通り、パニックもせず、ただ何も起きない**ものを拾う。
//!
//! [`Element::click`](crate::Element::click) に渡す処理の引数の型は、書いた側が決める。
//! `ViewContext` はどのアプリのものかを型では持っていないので、違う型を書いてもコンパイルは
//! 通り、押したときに型が合わず何もしない。画面は正しく描かれるので、押して初めて気づく。
//!
//! そこで `view()` を組む側 (ランタイム) がアプリの型を渡しておき、処理を結ぶ時点で
//! 突き合わせる。**押すまで待たずに、画面が出た時点で分かる。**
//!
//! 渡すのは debug ビルドだけ。渡していなければ何も調べない。

use std::any::{type_name, TypeId};
use std::cell::RefCell;

/// `view()` を組むあいだの見張り。[`ViewContext::checks`](crate::ViewContext::checks) が持つ。
///
/// `ViewContext` を手で組むテストは `ViewChecks::default()` を渡せばよい (何も調べない)。
#[derive(Default)]
pub struct ViewChecks {
    app: Option<(TypeId, &'static str)>,
    found: RefCell<Vec<String>>,
}

impl ViewChecks {
    /// 動いているアプリの型を `A` として見張る (ランタイム用)。
    pub fn for_app<A: 'static>() -> Self {
        Self { app: Some((TypeId::of::<A>(), type_name::<A>())), found: RefCell::default() }
    }

    /// `id` に結ぶ処理が `W` を受け取る。動いているアプリと違う型なら控える。
    pub(crate) fn click_takes<W: 'static>(&self, id: &str) {
        let Some((app, app_name)) = self.app else { return };
        if app == TypeId::of::<W>() {
            return;
        }
        self.found.borrow_mut().push(format!(
            "`.click(ctx, {id:?}, ..)` は押しても何も起きない: 処理は `&mut {}` を受け取るが、\
             動いているアプリは `{app_name}`。引数の型をアプリに合わせること",
            type_name::<W>(),
        ));
    }

    /// 控えたものを取り出す (ランタイム用)。`view()` を呼んだ後に。
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.found.borrow_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct App;
    struct Settings;

    #[test]
    fn a_handler_for_another_type_is_noted() {
        let checks = ViewChecks::for_app::<App>();
        checks.click_takes::<App>("right");
        assert!(checks.take().is_empty());

        checks.click_takes::<Settings>("wrong");
        let found = checks.take();
        assert_eq!(found.len(), 1);
        assert!(found[0].contains("\"wrong\""), "どの要素か: {}", found[0]);
        assert!(found[0].contains("Settings") && found[0].contains("App"), "両方の型: {}", found[0]);
        assert!(checks.take().is_empty(), "取り出したら空になる");
    }

    /// 型を渡していなければ (release、手で組んだ `ViewContext`) 何も言わない。
    #[test]
    fn nothing_is_checked_without_an_app_type() {
        let checks = ViewChecks::default();
        checks.click_takes::<Settings>("any");
        assert!(checks.take().is_empty());
    }
}
