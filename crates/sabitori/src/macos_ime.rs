//! macOS の入力モード切替を IME に確実に届ける。
//!
//! winit の view では、Ctrl+Space 等で入力ソース (例: 日本語 ⇄ 英字) を切り替えた直後の
//! 1 打が、15〜25% の確率で **1 つ前のモードのまま** IME に処理される (表示は切り替わって
//! いるのに「あ」のはずが `a`、`a` のはずが「あ」)。入力ソースの値自体は正しく変わっていて、
//! IMK セッションへのモード反映だけが取りこぼされる。
//!
//! 対策: keyDown が view に届く直前 (ローカルイベントモニタ) に入力ソースの変化を検知したら、
//! 現在の `NSTextInputContext` を deactivate → activate して IMK セッションを張り直す。
//! 切替の瞬間ではなく次の打鍵の直前に行うのは、切替時に張り直すと macOS の
//! 入力モード表示 (A/あ) が出なくなることがあるため。
//!
//! 変化の検知は 2 通り。(1) 自分の `NSTextInputContext` の入力ソースが前回の keyDown
//! から変わった。(2) システム全体の入力ソースが変わったという分散通知
//! (`TISNotifySelectedKeyboardInputSourceChanged`) が来た。(1) だけだと、コンテキスト側の
//! 値が古いまま固まったとき一度も張り直さず、表示は「あ」なのに英字のまま打ち続ける
//! (別マシンからキーを注入するツール経由の操作で入りやすく、入ると本体キーボードでも
//! 戻らない)。(2) はコンテキストの値に頼らないので、その状態からも抜けられる。
//! 入力モードの切替 (ことえりの日本語 ⇄ 英字) でもこの通知は来る。

#![cfg(target_os = "macos")]

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Once;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSEventMask, NSTextInputContext};
use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSString};

/// システム全体の入力ソースが変わったときの分散通知。中身 (object / userInfo) は空。
const SELECTED_SOURCE_CHANGED: &str = "com.apple.Carbon.TISNotifySelectedKeyboardInputSourceChanged";

thread_local! {
    /// 最後に keyDown を見た時点の、コンテキストの入力ソース ID。
    static LAST_SOURCE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// 前回の keyDown から、システム全体の入力ソースが変わったか。
/// 通知のブロックがどのスレッドで走っても良いように atomic にする。
static SYSTEM_SWITCHED: AtomicBool = AtomicBool::new(false);

static INSTALL: Once = Once::new();

/// プロセスに 1 度だけモニタを仕込む。IME を有効にするウィンドウ生成時に呼ぶ。
pub(crate) fn install_mode_resync() {
    INSTALL.call_once(|| {
        let Some(mtm) = MainThreadMarker::new() else { return };
        LAST_SOURCE.with(|l| *l.borrow_mut() = current_source(mtm));
        observe_system_switch();
        let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            resync_if_source_changed(mtm);
            event.as_ptr()
        });
        let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block) };
        // アプリの寿命中ずっと有効にしておく (removeMonitor しない)。
        std::mem::forget(monitor);
    });
}

/// システム全体の入力ソース切替を覚えておく。張り直し自体は次の keyDown で行う。
fn observe_system_switch() {
    let block = RcBlock::new(|_: NonNull<NSNotification>| {
        SYSTEM_SWITCHED.store(true, Ordering::SeqCst);
    });
    let name = NSString::from_str(SELECTED_SOURCE_CHANGED);
    let center = NSDistributedNotificationCenter::defaultCenter();
    let observer = unsafe { center.addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block) };
    // モニタと同じく、アプリの寿命中ずっと有効にしておく。
    std::mem::forget(observer);
}

fn resync_if_source_changed(mtm: MainThreadMarker) {
    let current = current_source(mtm);
    let context_changed = LAST_SOURCE.with(|l| source_changed(&mut l.borrow_mut(), current));
    let system_switched = SYSTEM_SWITCHED.swap(false, Ordering::SeqCst);
    if !should_resync(context_changed, system_switched) {
        return;
    }
    if let Some(ctx) = NSTextInputContext::currentInputContext(mtm) {
        ctx.deactivate();
        ctx.activate();
    }
}

/// 張り直すか。コンテキストの値が固まっていても、システムの切替を見たら張り直す。
fn should_resync(context_changed: bool, system_switched: bool) -> bool {
    context_changed || system_switched
}

fn current_source(mtm: MainThreadMarker) -> Option<String> {
    let ctx = NSTextInputContext::currentInputContext(mtm)?;
    ctx.selectedKeyboardInputSource().map(|s| s.to_string())
}

/// 入力ソースが前回から変わったか。変わっていれば `last` を更新する。
/// 取得できなかった (`None`) 場合は変化とみなさない。
fn source_changed(last: &mut Option<String>, current: Option<String>) -> bool {
    match current {
        Some(cur) if last.as_deref() != Some(cur.as_str()) => {
            let was_known = last.is_some();
            *last = Some(cur);
            was_known
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{should_resync, source_changed};

    const JA: &str = "com.apple.inputmethod.Kotoeri.RomajiTyping.Japanese";
    const EN: &str = "com.apple.inputmethod.Kotoeri.RomajiTyping.Roman";

    #[test]
    fn detects_switch_and_updates_last() {
        let mut last = Some(EN.to_string());
        assert!(source_changed(&mut last, Some(JA.to_string())));
        assert_eq!(last.as_deref(), Some(JA));
        assert!(source_changed(&mut last, Some(EN.to_string())));
    }

    #[test]
    fn same_source_is_not_a_change() {
        let mut last = Some(JA.to_string());
        assert!(!source_changed(&mut last, Some(JA.to_string())));
    }

    #[test]
    fn first_observation_only_records() {
        let mut last = None;
        assert!(!source_changed(&mut last, Some(JA.to_string())));
        assert_eq!(last.as_deref(), Some(JA));
    }

    #[test]
    fn unknown_current_is_ignored() {
        let mut last = Some(JA.to_string());
        assert!(!source_changed(&mut last, None));
        assert_eq!(last.as_deref(), Some(JA));
    }

    #[test]
    fn system_switch_resyncs_even_if_context_is_stuck() {
        // コンテキストの値が古いまま (変化なし) でも、システムの切替を見たら張り直す
        let mut last = Some(EN.to_string());
        let context_changed = source_changed(&mut last, Some(EN.to_string()));
        assert!(should_resync(context_changed, true));
    }

    #[test]
    fn no_change_anywhere_does_not_resync() {
        assert!(!should_resync(false, false));
    }

    #[test]
    fn context_change_alone_still_resyncs() {
        assert!(should_resync(true, false));
    }
}
