//! Android のソフトキーボードから文字を受け取る。
//!
//! winit は Android で IME のイベントを出さない。キーボードは
//! `Window::set_ime_allowed` で出し入れでき、英数は普通の打鍵として届くが、
//! **かな漢字変換の結果は打鍵にならない**。GameActivity (`android-game-activity`)
//! は IME が編集している文字列をまるごと持っているので、それを毎周回のぞいて、
//! 前回との差を「消す・足す」に直して流す。iOS (`ios_keyboard`) と同じやり方で、
//! 変換中の文字もそのまま打たれ、確定で打ち直される。
//!
//! NativeActivity にはその文字列が無い (いつも空) ので、何もしない。
//!
//! 文字列の先頭にはいつも [`ANCHOR`] を 1 文字置く。空の欄で消すキーを押しても
//! IME は「消すものが無い」と何も言ってこないので、消せる 1 文字を見せておき、
//! それが消えたら「消すキーが押された」と読む。
//!
//! # 外付けキーボード
//!
//! IME は、入力欄 (`InputConnection`) を渡された画面の打鍵だけを変換する。
//! GameActivity がそれを渡すのはソフトキーボードを出している間だけで、出さずに
//! 外付けキーボードで打つと、日本語にしてあってもローマ字のまま届く。渡すかどうかを
//! 決めるのは Java 側なので、アプリの Activity が外付けキーボードのあるときにも渡し
//! (`InputEnabledSurfaceView.onCreateInputConnection` を上書きする)、そのことを
//! [`set_hardware`] で知らせる。知らされている間は、
//!
//! - 焦点があれば、ソフトキーボードを出していなくても文字列を読む。
//! - 変換中の文字は打たずに [`KbEvent::Preedit`]、確定した文字だけを
//!   [`KbEvent::Commit`] で渡す (デスクトップの IME と同じ)。IME が使わなかった
//!   打鍵は、いつもどおり winit から届く。
//!
//! IME によっては、英語でも単語を変換中として抱え、直し、前の語を取り直す
//! (Samsung のキーボード: `com` のあとの `d` が `comcomd` になった)。端末のように
//! 打ったまま届いてほしいアプリは、IME の言語が英語のときの打鍵を、描画面の
//! `onKeyPreIme` で IME を通さずに Activity へ渡すとよい。
//!
//! winit は Android の修飾キーも知らせない。アプリの Activity が `onKeyDown` /
//! `onKeyUp` で [`key_meta`] を呼べば、その打鍵の修飾キーになる。

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use sabitori_input::Modifiers;

/// IME の編集文字列から読み取った入力。
#[derive(Debug, PartialEq)]
pub enum KbEvent {
    /// 足された文字。
    Text(String),
    /// 1 文字消された。
    Backspace,
    /// 改行キー。
    Enter,
    /// 変換中の文字 (`InputEvent::ImePreedit`) と、その中のカーソル (バイト位置)。
    /// 空なら、変換が終わった。外付けキーボードのときだけ ([`set_hardware`])。
    Preedit { text: String, cursor: Option<(usize, usize)> },
    /// 変換から確定した文字 (`InputEvent::ImeCommit`)。
    Commit(String),
}

/// いまの入力欄が、外付けキーボードのためのもの ([`set_hardware`])。
static HARDWARE: AtomicBool = AtomicBool::new(false);

/// Java 側が IME に渡した入力欄が、外付けキーボードで打つためのもの (ソフト
/// キーボードは出していない) かどうか。モジュールの説明を参照。どのスレッドから
/// 呼んでもよい。
pub fn set_hardware(on: bool) {
    if HARDWARE.swap(on, Ordering::AcqRel) != on {
        crate::wake::wake();
    }
}

/// [`set_hardware`] で知らされた、今の状態。
pub fn hardware() -> bool {
    HARDWARE.load(Ordering::Acquire)
}

/// まだ winit から届いていない打鍵の、押下か離しかと修飾キー。
static KEYS: Mutex<VecDeque<(bool, i32)>> = Mutex::new(VecDeque::new());

/// 打鍵を winit に渡す直前に、その修飾キー (`KeyEvent.getMetaState()`) を知らせる。
/// 音量キーは winit が渡してこないので、知らせない。
pub fn key_meta(pressed: bool, meta: i32) {
    if let Ok(mut keys) = KEYS.lock() {
        keys.push_back((pressed, meta));
    }
}

/// winit から届いた打鍵の修飾キー。知らされていなければ `None`。
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn take_key_meta(pressed: bool) -> Option<Modifiers> {
    take_meta(&mut *KEYS.lock().ok()?, pressed)
}

/// 打鍵は 1 つずつ同じ順で届く。押下と離しが食い違ったら、どこかで 1 つ落ちている
/// ので、合う所まで捨てる。
fn take_meta(keys: &mut VecDeque<(bool, i32)>, pressed: bool) -> Option<Modifiers> {
    while let Some((down, meta)) = keys.pop_front() {
        if down == pressed {
            return Some(crate::android_pointer::modifiers_of(meta));
        }
    }
    None
}

/// 編集文字列のある時点の姿。範囲は Java の数え方 (UTF-16 の単位)。
#[derive(Debug, Clone, Copy)]
pub struct Field<'a> {
    pub text: &'a str,
    /// 変換中の範囲。
    pub composing: Option<(usize, usize)>,
    /// 選択範囲 (カーソル)。
    pub selection: (usize, usize),
}

/// UTF-16 で `at` 単位目の、バイト位置。
fn byte_at(text: &str, at: usize) -> usize {
    let mut units = 0;
    for (i, ch) in text.char_indices() {
        if units >= at {
            return i;
        }
        units += ch.len_utf16();
    }
    text.len()
}

/// 変換中の文字と、その中のカーソル (バイト位置)。
type Marked = (String, Option<(usize, usize)>);

impl Field<'_> {
    /// 変換中の文字を抜いた文字列と、変換中の文字。
    fn split(&self) -> (String, Marked) {
        let order = |(a, b): (usize, usize)| (byte_at(self.text, a.min(b)), byte_at(self.text, a.max(b)));
        let Some((start, end)) = self.composing.map(order).filter(|(a, b)| a < b) else {
            return (self.text.to_string(), (String::new(), None));
        };
        let (from, to) = order(self.selection);
        let cursor = (from >= start && to <= end).then(|| (from - start, to - start));
        let plain = [&self.text[..start], &self.text[end..]].concat();
        (plain, (self.text[start..end].to_string(), cursor))
    }
}

/// 文字列の先頭に置く 1 文字 (モジュールの説明を参照)。
pub const ANCHOR: &str = " ";

/// 変換中でないとき、確定済みの文字がこれより長くなったら [`ANCHOR`] だけに戻す。
const KEEP: usize = 32;

/// IME の文字列が `old` から `new` になった。打鍵に直したものと、次に IME へ
/// 見せ直すべきかどうか (見せ直すなら [`ANCHOR`] だけにする)。
///
/// `composing` は変換中 (未確定の文字がある)。そのあいだは見せ直さない ──
/// 変換が途切れる。ただし改行 (送った 1 行) があれば、変換中でも見せ直す。
/// 送った文が IME の手元に残っていると、それを確定し直して、もう一度打たれる
/// (外部キーボードで日本語を打つと、送った文が次の入力欄に残った)。外部
/// キーボードの打鍵には、GameTextInput が毎回「変換中」の印を付けるので、
/// 変換中を待つといつまでも見せ直せない。
pub fn delta(old: &str, new: &str, composing: bool) -> (Vec<KbEvent>, bool) {
    let mut out = Vec::new();
    let old_body: Vec<char> = old.strip_prefix(ANCHOR).unwrap_or(old).chars().collect();
    let Some(body) = new.strip_prefix(ANCHOR) else {
        // 置いておいた 1 文字ごと消された: 見えていたぶん全部と、もう 1 回。
        out.extend(old_body.iter().map(|_| KbEvent::Backspace));
        out.push(KbEvent::Backspace);
        push_text(&mut out, new);
        return (out, true);
    };
    let new_body: Vec<char> = body.chars().collect();
    let common = old_body.iter().zip(&new_body).take_while(|(a, b)| a == b).count();
    out.extend((common..old_body.len()).map(|_| KbEvent::Backspace));
    push_text(&mut out, &new_body[common..].iter().collect::<String>());
    let sent = out.contains(&KbEvent::Enter);
    (out, sent || (!composing && new_body.len() > KEEP))
}

/// IME の文字列の読み手。
///
/// 見せ直し ([`ANCHOR`] だけに戻す) は Java の UI スレッドで**後から**行われ、
/// 頼んでもすぐには文字列が変わらない。届く前に読んだ文字列を「見せ直したあと」
/// と比べると、見せ直す前の文字列をまるごと新しい入力と読んでしまう (送った
/// 1 行がもう一度送られ、起動直後には消すキーが何十回も押された)。なので頼んだ
/// ときの文字列を覚えておき、そこから変わるまでは、まだ届いていないと読む。
#[derive(Debug)]
pub struct Reader {
    /// 前回読んだ文字列。
    last: String,
    /// 見せ直しを頼んで、まだ届いていない: 頼んだときの文字列。
    pending: Option<String>,
    /// 前回の変換中の文字 ([`read_field`](Reader::read_field))。
    marked: Marked,
}

impl Reader {
    /// 見せ直しを頼んだところから読み始める。`now` はそのときの文字列。
    pub fn after_reset(now: &str) -> Self {
        Reader { last: now.to_string(), pending: Some(now.to_string()), marked: Marked::default() }
    }

    /// [`read`](Reader::read) に、変換中の文字を分けることを足したもの: 変換中の
    /// 文字は打たずに [`KbEvent::Preedit`] で、そこから確定した文字は
    /// [`KbEvent::Commit`] で渡す。`split` が偽なら分けない (変換中の文字も打つ)。
    pub fn read_field(&mut self, field: Field<'_>, split: bool) -> (Vec<KbEvent>, bool) {
        let composing = field.composing.is_some_and(|(a, b)| a != b);
        let (plain, marked) = if split { field.split() } else { (field.text.to_string(), Marked::default()) };
        let (edits, ask) = self.read(&plain, composing);
        let was = std::mem::replace(&mut self.marked, marked.clone());
        let composed = !was.0.is_empty();
        let mut out = Vec::new();
        // 文字が変わるなら、変換中の表示を先に消す (winit も確定の直前に空を送る)。
        if composed && (!edits.is_empty() || marked.0.is_empty()) {
            out.push(KbEvent::Preedit { text: String::new(), cursor: None });
        }
        let edited = !edits.is_empty();
        out.extend(edits.into_iter().map(|e| match e {
            KbEvent::Text(s) if composed => KbEvent::Commit(s),
            e => e,
        }));
        if !marked.0.is_empty() && (edited || marked != was) {
            out.push(KbEvent::Preedit { text: marked.0, cursor: marked.1 });
        }
        (out, ask)
    }

    /// 文字列が `now` (`composing`: 変換中) になっていた。打鍵に直したものと、
    /// 見せ直しを頼むべきかどうか。頼むなら、届くまで次は頼まない。
    pub fn read(&mut self, now: &str, composing: bool) -> (Vec<KbEvent>, bool) {
        if now == self.last {
            return (Vec::new(), false);
        }
        if let Some(stale) = &self.pending {
            // 届く前に IME が書き足しただけなら、頼んだときの文字列が頭に残っている。
            // 先頭の 1 文字だけ・それが消えた文字列 (空など) は、見せ直したあとの
            // 文字列にも頭に付くので当てない。
            let not_yet = stale != ANCHOR && stale.starts_with(ANCHOR) && now.starts_with(stale.as_str());
            if !not_yet {
                self.pending = None;
                self.last = ANCHOR.to_string();
            }
        }
        let (events, again) = delta(&self.last, now, composing);
        self.last = now.to_string();
        let ask = again && self.pending.is_none();
        if ask {
            self.pending = Some(now.to_string());
        }
        (events, ask)
    }
}

/// `text` を、改行のところで切って足す。
fn push_text(out: &mut Vec<KbEvent>, text: &str) {
    let mut run = String::new();
    for ch in text.chars() {
        if ch == '\n' || ch == '\r' {
            if !run.is_empty() {
                out.push(KbEvent::Text(std::mem::take(&mut run)));
            }
            out.push(KbEvent::Enter);
        } else {
            run.push(ch);
        }
    }
    if !run.is_empty() {
        out.push(KbEvent::Text(run));
    }
}

#[cfg(all(target_os = "android", feature = "android-game-activity"))]
mod live {
    use std::cell::RefCell;

    use sabitori_window::android::AndroidApp;
    use winit::platform::android::activity::input::{ImeOptions, InputType, TextInputAction, TextInputState, TextSpan};

    use super::{ANCHOR, Field, KbEvent, Reader};

    thread_local! {
        /// `None`: キーボードを出していない。
        static READER: RefCell<Option<Reader>> = const { RefCell::new(None) };
    }

    fn reset(app: &AndroidApp) {
        let at = ANCHOR.len();
        app.set_text_input_state(TextInputState {
            text: ANCHOR.to_string(),
            selection: TextSpan { start: at, end: at },
            compose_region: None,
        });
    }

    /// キーボードを出す / しまうのに合わせて呼ぶ。出すときに、改行キーが改行を
    /// 入れる・全画面の入力欄を出さない、と IME に伝える。
    pub fn set_active(app: &AndroidApp, active: bool) {
        READER.with(|reader| {
            let mut reader = reader.borrow_mut();
            if active == reader.is_some() {
                return;
            }
            if active {
                app.set_ime_editor_info(
                    InputType::TYPE_CLASS_TEXT | InputType::TYPE_TEXT_FLAG_MULTI_LINE,
                    TextInputAction::None,
                    ImeOptions::IME_FLAG_NO_FULLSCREEN,
                );
                reset(app);
                *reader = Some(Reader::after_reset(&app.text_input_state().text));
            } else {
                *reader = None;
            }
        });
    }

    /// 前回からの入力。`split`: 変換中の文字を分けて渡す ([`Reader::read_field`])。
    pub fn drain(app: &AndroidApp, split: bool) -> Vec<KbEvent> {
        READER.with(|reader| {
            let mut reader = reader.borrow_mut();
            let Some(reader) = reader.as_mut() else { return Vec::new() };
            let state = app.text_input_state();
            let field = Field {
                text: &state.text,
                composing: state.compose_region.map(|r| (r.start, r.end)),
                selection: (state.selection.start, state.selection.end),
            };
            let (events, ask) = reader.read_field(field, split);
            if ask {
                reset(app);
            }
            events
        })
    }
}

#[cfg(all(target_os = "android", feature = "android-game-activity"))]
pub use live::{drain, set_active};

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> KbEvent {
        KbEvent::Text(s.to_string())
    }

    #[test]
    fn typed_letters_are_added() {
        assert_eq!(delta(" ", " a", false), (vec![text("a")], false));
        assert_eq!(delta(" a", " ab", false), (vec![text("b")], false));
    }

    #[test]
    fn a_conversion_retypes_what_it_replaces() {
        // 「にほん」と打って「日本」に確定する。
        assert_eq!(delta(" ", " に", true), (vec![text("に")], false));
        assert_eq!(delta(" にほん", " 日本", false), (
            vec![KbEvent::Backspace, KbEvent::Backspace, KbEvent::Backspace, text("日本")],
            false
        ));
    }

    #[test]
    fn deleting_past_the_start_is_a_backspace() {
        // 何も打っていない欄で消すキー: 置いておいた 1 文字が消える。
        assert_eq!(delta(" ", "", false), (vec![KbEvent::Backspace], true));
        // 打ったものがあれば、まずそれが消える。
        assert_eq!(delta(" ab", " a", false), (vec![KbEvent::Backspace], false));
        // IME がまるごと置き換えた。
        assert_eq!(delta(" ab", "x", false), (vec![KbEvent::Backspace, KbEvent::Backspace, KbEvent::Backspace, text("x")], true));
    }

    #[test]
    fn a_newline_is_the_enter_key() {
        assert_eq!(delta(" ls", " ls\n", false), (vec![KbEvent::Enter], true));
        assert_eq!(delta(" ", " a\nb", false), (vec![text("a"), KbEvent::Enter, text("b")], true));
    }

    /// 送った 1 行は IME に見せたままにしない。変換中の印が付いていても。
    #[test]
    fn a_sent_line_is_taken_back_from_the_ime_even_mid_conversion() {
        assert_eq!(delta(" 送る", " 送る\n", true), (vec![KbEvent::Enter], true));
    }

    /// 送った 1 行は、見せ直しが IME に届くまで読み直しても、もう一度は送らない
    /// (実機で `echo Q7` が 2 回実行された)。
    #[test]
    fn a_sent_line_is_sent_once_while_the_reset_is_on_its_way() {
        let mut r = Reader::after_reset(" ");
        assert_eq!(r.read(" ", false), (vec![], false));
        assert_eq!(r.read(" ls", false), (vec![text("ls")], false));
        assert_eq!(r.read(" ls\n", false), (vec![KbEvent::Enter], true));
        // まだ届いていない。
        assert_eq!(r.read(" ls\n", false), (vec![], false));
        // 届いた。
        assert_eq!(r.read(" ", false), (vec![], false));
        assert_eq!(r.read(" a", false), (vec![text("a")], false));
    }

    /// 起動直後の空の文字列は、見せ直しが届くまで「消すキー」と読まない
    /// (実機で起動のたびに 31 回押されていた)。
    #[test]
    fn the_empty_text_before_the_first_reset_lands_is_not_a_backspace() {
        let mut r = Reader::after_reset("");
        assert_eq!(r.read("", false), (vec![], false));
        assert_eq!(r.read(" ", false), (vec![], false));
        assert_eq!(r.read(" a", false), (vec![text("a")], false));
    }

    /// 届いた直後に打たれていても、見せ直したあとの文字列として読む。
    #[test]
    fn typing_right_after_the_reset_lands_is_read_from_the_anchor() {
        let mut r = Reader::after_reset(" ");
        r.read(" ls\n", false);
        assert_eq!(r.read(" a", false), (vec![text("a")], false));
    }

    /// 届く前に IME が書き足したぶんは、その分だけ打つ。2 行目を送っても
    /// 見せ直しは重ねて頼まない (後から届いた 2 回目が、打ったばかりの字を消す)。
    #[test]
    fn what_the_ime_adds_before_the_reset_lands_is_typed_once() {
        let mut r = Reader::after_reset(" ");
        assert_eq!(r.read(" ls\n", false), (vec![text("ls"), KbEvent::Enter], true));
        assert_eq!(r.read(" ls\npwd\n", false), (vec![text("pwd"), KbEvent::Enter], false));
        assert_eq!(r.read(" ", false), (vec![], false));
        assert_eq!(r.read(" b", false), (vec![text("b")], false));
    }

    #[test]
    fn a_long_committed_text_is_shown_afresh_but_never_mid_conversion() {
        let long = format!(" {}", "x".repeat(KEEP + 1));
        assert!(delta(" ", &long, false).1);
        assert!(!delta(" ", &long, true).1);
    }

    fn preedit(s: &str, at: usize) -> KbEvent {
        KbEvent::Preedit { text: s.to_string(), cursor: Some((at, at)) }
    }

    fn no_preedit() -> KbEvent {
        KbEvent::Preedit { text: String::new(), cursor: None }
    }

    /// `text` のうち `from..to` (UTF-16) が変換中で、カーソルはその後ろ。
    fn composing(text: &str, from: usize, to: usize) -> Field<'_> {
        Field { text, composing: Some((from, to)), selection: (to, to) }
    }

    fn settled(text: &str) -> Field<'_> {
        let end = text.encode_utf16().count();
        Field { text, composing: None, selection: (end, end) }
    }

    /// 外付けキーボードで「日本」と打つ: 変換中の文字は 1 つも打たれず、確定した
    /// 文字だけが 1 回で届く。
    #[test]
    fn a_hardware_composition_is_shown_and_only_its_result_is_typed() {
        let mut r = Reader::after_reset(" ");
        assert_eq!(r.read_field(composing(" n", 1, 2), true).0, vec![preedit("n", 1)]);
        assert_eq!(r.read_field(composing(" に", 1, 2), true).0, vec![preedit("に", 3)]);
        assert_eq!(r.read_field(composing(" にほん", 1, 4), true).0, vec![preedit("にほん", 9)]);
        // 変わっていなければ何も言わない。
        assert_eq!(r.read_field(composing(" にほん", 1, 4), true).0, vec![]);
        assert_eq!(r.read_field(composing(" 日本", 1, 3), true).0, vec![preedit("日本", 6)]);
        assert_eq!(
            r.read_field(settled(" 日本"), true).0,
            vec![no_preedit(), KbEvent::Commit("日本".into())]
        );
        assert_eq!(r.read_field(settled(" 日本"), true).0, vec![]);
    }

    /// 確定と次の変換の始まりを、1 度に読んだとき。
    #[test]
    fn a_commit_and_the_next_composition_read_at_once_keep_their_order() {
        let mut r = Reader::after_reset(" ");
        r.read_field(composing(" 日本", 1, 3), true);
        assert_eq!(
            r.read_field(composing(" 日本ご", 3, 4), true).0,
            vec![no_preedit(), KbEvent::Commit("日本".into()), preedit("ご", 3)]
        );
    }

    /// 変換をやめたら表示を消すだけで、何も打たない・消さない。
    #[test]
    fn an_abandoned_composition_types_nothing() {
        let mut r = Reader::after_reset(" ");
        r.read_field(composing(" に", 1, 2), true);
        assert_eq!(r.read_field(settled(" "), true).0, vec![no_preedit()]);
    }

    /// 変換を経ずに足された文字は、打った文字。
    #[test]
    fn text_put_in_without_a_composition_is_typed() {
        let mut r = Reader::after_reset(" ");
        assert_eq!(r.read_field(settled(" 、"), true).0, vec![text("、")]);
    }

    /// 変換中の範囲は UTF-16 の数え方で来る (絵文字は 2 つに数える)。
    #[test]
    fn the_composing_range_is_counted_the_way_java_counts() {
        let mut r = Reader::after_reset(" 😀");
        assert_eq!(r.read_field(composing(" 😀に", 3, 4), true).0, vec![preedit("に", 3)]);
    }

    /// 長い確定のあとの見せ直しは、変換中には頼まない。
    #[test]
    fn the_field_is_not_reset_under_a_composition() {
        let long = format!(" {}", "字".repeat(KEEP + 1));
        let n = KEEP + 2;
        let mut r = Reader::after_reset(" ");
        assert!(!r.read_field(composing(&long, 1, n), true).1);
        assert!(r.read_field(settled(&long), true).1);
    }

    /// ソフトキーボード (分けない) は、これまでどおり変換中の文字も打つ。
    #[test]
    fn the_soft_keyboard_still_types_what_is_being_composed() {
        let mut r = Reader::after_reset(" ");
        assert_eq!(r.read_field(composing(" に", 1, 2), false).0, vec![text("に")]);
        assert_eq!(r.read_field(settled(" 二"), false).0, vec![KbEvent::Backspace, text("二")]);
    }

    #[test]
    fn each_key_gets_the_modifiers_it_was_pressed_with() {
        // Ctrl を押して C、どちらも離す。読むのが遅れても C は Ctrl 付き。
        let mut keys = VecDeque::from([(true, 0x1000), (true, 0x1000), (false, 0x1000), (false, 0)]);
        assert!(take_meta(&mut keys, true).unwrap().ctrl);
        assert!(take_meta(&mut keys, true).unwrap().ctrl);
        assert!(take_meta(&mut keys, false).unwrap().ctrl);
        assert!(!take_meta(&mut keys, false).unwrap().ctrl);
        assert_eq!(take_meta(&mut keys, true), None);
        // 1 つ落ちても、次の押下で揃う。
        let mut keys = VecDeque::from([(false, 0), (true, 0x1)]);
        assert!(take_meta(&mut keys, true).unwrap().shift);
    }
}
