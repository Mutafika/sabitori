//! Android: マウス・トラックパッドを、指ではなくマウスとして受け取る。
//!
//! winit 0.30 の Android は、ポインタの出来事を何が起こしたかを言わずに全部
//! `Touch` で渡し、ホバー・ホイール・どのボタンかは捨てる。なのでマウスは指に
//! なる — 引きずると選択ではなくスクロールし、右ボタンは左と同じで、ホイールは
//! 何も起こさない。iPad の `ios_pointer` と同じ穴。
//!
//! Android でそれを見分けられるのは Java 側だけで、sabitori は Java を持たない。
//! アプリの Activity がマウスの `MotionEvent` を winit へ渡さずに [`push`] へ
//! 渡せば、ランタイムがデスクトップのマウスと同じ道 (`MouseInput` /
//! `CursorMoved` / `MouseWheel`) で配る。GameActivity なら
//! `processMotionEvent` を上書きするだけでよい (座標は描画面の中の px で来る):
//!
//! ```java
//! @Override
//! protected boolean processMotionEvent(MotionEvent ev) {
//!     if (!ev.isFromSource(InputDevice.SOURCE_MOUSE)) return super.processMotionEvent(ev);
//!     pointed(ev.getActionMasked(), ev.getX(), ev.getY(), ev.getButtonState(), ev.getMetaState(),
//!             ev.getAxisValue(MotionEvent.AXIS_HSCROLL), ev.getAxisValue(MotionEvent.AXIS_VSCROLL),
//!             Build.VERSION.SDK_INT >= 29 ? ev.getClassification() : 0);
//!     return true;
//! }
//! ```
//!
//! 渡さなければ、これまでどおり指として扱う。

use std::collections::VecDeque;
use std::sync::Mutex;

use sabitori_input::{Modifiers, MouseButton, WheelPhase};

/// マウスの `MotionEvent` 1 つ分。数はどれも Android のもの (`MotionEvent` /
/// `KeyEvent` の定数) のまま。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Motion {
    /// `getActionMasked()`。
    pub action: i32,
    /// `getX()` / `getY()`: 描画面の中の物理 px。
    pub x: f32,
    pub y: f32,
    /// `getButtonState()`。
    pub buttons: i32,
    /// `getMetaState()`。
    pub meta: i32,
    /// `AXIS_HSCROLL` / `AXIS_VSCROLL`: ホイールの刻み (右・上が正)。
    pub hscroll: f32,
    pub vscroll: f32,
    /// `getClassification()` (API 29 未満は 0)。
    pub classification: i32,
}

// `MotionEvent.ACTION_*`
const DOWN: i32 = 0;
const UP: i32 = 1;
const MOVE: i32 = 2;
const CANCEL: i32 = 3;
const HOVER_MOVE: i32 = 7;
const SCROLL: i32 = 8;
const HOVER_ENTER: i32 = 9;
const BUTTON_PRESS: i32 = 11;
const BUTTON_RELEASE: i32 = 12;

/// `MotionEvent.BUTTON_PRIMARY` と、その他のボタン。戻る (8)・進む (16) は、
/// Android が別に「戻る」「進む」キーとしても送ってくるので、ここでは見ない。
const PRIMARY: i32 = 1;
const BUTTONS: [(i32, MouseButton); 3] =
    [(PRIMARY, MouseButton::Left), (2, MouseButton::Right), (4, MouseButton::Middle)];

/// `MotionEvent.CLASSIFICATION_TWO_FINGER_SWIPE`: トラックパッドの 2 本指。ボタンを
/// 押していない 1 本の指が動いたように届く。
const TWO_FINGER_SWIPE: i32 = 3;

/// デスクトップのマウスに直した出来事。座標は物理 px。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PointerEvent {
    Moved { x: f32, y: f32 },
    Pressed(MouseButton),
    Released(MouseButton),
    /// ホイールの刻み (winit の `LineDelta` の向き: 中身が右・下へ動くのが正)。
    Wheel { dx: f32, dy: f32 },
    /// トラックパッドの 2 本指 (`PixelDelta`)。
    Glide { dx: f32, dy: f32, phase: WheelPhase },
}

/// Android の修飾キー (`KeyEvent.getMetaState()` / `MotionEvent.getMetaState()`)。
pub(crate) fn modifiers_of(meta: i32) -> Modifiers {
    Modifiers {
        shift: meta & 0x1 != 0,
        alt: meta & 0x2 != 0,
        ctrl: meta & 0x1000 != 0,
        meta: meta & 0x1_0000 != 0,
    }
}

/// `MotionEvent` の列をマウスの出来事に直す。押下・離しは、ボタンの並びの前回との
/// 差で読む (左を押したまま右を押すと `ACTION_DOWN` は来ない、など、どの知らせで
/// 変わるかがまちまちなので)。
#[derive(Debug, Default)]
pub(crate) struct Decoder {
    /// いま押しているボタン。
    held: i32,
    /// ボタンを言わずに押してきた (トラックパッドの軽いタップなど)。離すまで左とみなす。
    bare: bool,
    /// 2 本指で送っている途中: 前の位置。
    glide: Option<(f32, f32)>,
}

impl Decoder {
    pub(crate) fn read(&mut self, m: &Motion) -> Vec<PointerEvent> {
        let mut out = Vec::new();
        if m.classification == TWO_FINGER_SWIPE || self.glide.is_some() {
            self.read_glide(m, &mut out);
            return out;
        }
        // ほかのトラックパッドのしぐさ (3 本指・ピンチ) は押下ではない。
        if m.classification > TWO_FINGER_SWIPE {
            return out;
        }
        if !matches!(
            m.action,
            DOWN | UP | MOVE | CANCEL | HOVER_MOVE | HOVER_ENTER | SCROLL | BUTTON_PRESS | BUTTON_RELEASE
        ) {
            // 押す直前にも来る `HOVER_EXIT` を含む。窓を出たのとは見分けられない。
            return out;
        }
        out.push(PointerEvent::Moved { x: m.x, y: m.y });
        if m.action == SCROLL {
            if m.hscroll != 0.0 || m.vscroll != 0.0 {
                out.push(PointerEvent::Wheel { dx: -m.hscroll, dy: m.vscroll });
            }
            return out;
        }
        if m.action == DOWN {
            self.bare = m.buttons == 0;
        }
        let now = if matches!(m.action, UP | CANCEL) {
            self.bare = false;
            0
        } else if self.bare {
            m.buttons | PRIMARY
        } else {
            m.buttons
        };
        for (bit, button) in BUTTONS {
            match (self.held & bit != 0, now & bit != 0) {
                (false, true) => out.push(PointerEvent::Pressed(button)),
                (true, false) => out.push(PointerEvent::Released(button)),
                _ => {}
            }
        }
        self.held = now;
        out
    }

    fn read_glide(&mut self, m: &Motion, out: &mut Vec<PointerEvent>) {
        let (px, py) = self.glide.unwrap_or((m.x, m.y));
        let (dx, dy) = (m.x - px, m.y - py);
        match m.action {
            DOWN => {
                // 届け先は始めの位置で決まる。送っている間、ポインタは動かさない。
                out.push(PointerEvent::Moved { x: m.x, y: m.y });
                out.push(PointerEvent::Glide { dx: 0.0, dy: 0.0, phase: WheelPhase::Started });
                self.glide = Some((m.x, m.y));
            }
            MOVE => {
                out.push(PointerEvent::Glide { dx, dy, phase: WheelPhase::Moved });
                self.glide = Some((m.x, m.y));
            }
            UP | CANCEL => {
                let phase = if m.action == UP { WheelPhase::Ended } else { WheelPhase::Cancelled };
                out.push(PointerEvent::Glide { dx: 0.0, dy: 0.0, phase });
                self.glide = None;
            }
            _ => {}
        }
    }
}

struct Inbox {
    motions: VecDeque<Motion>,
    decoder: Decoder,
}

static INBOX: Mutex<Inbox> =
    Mutex::new(Inbox { motions: VecDeque::new(), decoder: Decoder { held: 0, bare: false, glide: None } });

/// マウスの `MotionEvent` を渡す。Java の UI スレッドから呼んでよい (どのスレッド
/// からでもよい)。ランタイムを起こし、次の周回で配らせる。
pub fn push(motion: Motion) {
    if let Ok(mut inbox) = INBOX.lock() {
        // 描けていない間にたまったホバーは、最後の 1 つだけ要る。
        if motion.action == HOVER_MOVE
            && let Some(last) = inbox.motions.back_mut()
            && last.action == HOVER_MOVE
        {
            *last = motion;
        } else {
            inbox.motions.push_back(motion);
        }
    }
    crate::wake::wake();
}

/// たまった出来事を、そのときの修飾キーと一緒に。
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn drain() -> Vec<(Modifiers, PointerEvent)> {
    let Ok(mut inbox) = INBOX.lock() else { return Vec::new() };
    let Inbox { motions, decoder } = &mut *inbox;
    motions
        .drain(..)
        .flat_map(|m| {
            let mods = modifiers_of(m.meta);
            decoder.read(&m).into_iter().map(move |ev| (mods, ev))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(action: i32, x: f32, y: f32, buttons: i32) -> Motion {
        Motion { action, x, y, buttons, ..Motion::default() }
    }

    fn read_all(motions: &[Motion]) -> Vec<PointerEvent> {
        let mut d = Decoder::default();
        motions.iter().flat_map(|m| d.read(m)).filter(|e| !matches!(e, PointerEvent::Moved { .. })).collect()
    }

    /// 左クリック。Android は押下を `DOWN` と `BUTTON_PRESS`、離しを
    /// `BUTTON_RELEASE` と `UP` の 2 つずつで送ってくる。
    #[test]
    fn a_click_is_one_press_and_one_release() {
        assert_eq!(
            read_all(&[
                at(HOVER_MOVE, 5.0, 5.0, 0),
                at(DOWN, 5.0, 5.0, 1),
                at(BUTTON_PRESS, 5.0, 5.0, 1),
                at(BUTTON_RELEASE, 5.0, 5.0, 0),
                at(UP, 5.0, 5.0, 0),
            ]),
            vec![PointerEvent::Pressed(MouseButton::Left), PointerEvent::Released(MouseButton::Left)]
        );
    }

    #[test]
    fn the_right_button_is_a_right_click() {
        assert_eq!(
            read_all(&[at(DOWN, 1.0, 1.0, 2), at(BUTTON_PRESS, 1.0, 1.0, 2), at(UP, 1.0, 1.0, 0)]),
            vec![PointerEvent::Pressed(MouseButton::Right), PointerEvent::Released(MouseButton::Right)]
        );
    }

    /// 引きずりは押したままの移動で、押した所から順に届く。
    #[test]
    fn a_drag_moves_between_press_and_release() {
        let mut d = Decoder::default();
        let seen: Vec<_> = [at(DOWN, 1.0, 1.0, 1), at(MOVE, 9.0, 1.0, 1), at(UP, 9.0, 1.0, 0)]
            .iter()
            .flat_map(|m| d.read(m))
            .collect();
        assert_eq!(
            seen,
            vec![
                PointerEvent::Moved { x: 1.0, y: 1.0 },
                PointerEvent::Pressed(MouseButton::Left),
                PointerEvent::Moved { x: 9.0, y: 1.0 },
                PointerEvent::Moved { x: 9.0, y: 1.0 },
                PointerEvent::Released(MouseButton::Left),
            ]
        );
    }

    /// 左を押したまま右を押す: 2 つ目のボタンに `DOWN` は来ない。
    #[test]
    fn a_second_button_is_seen_without_a_down() {
        assert_eq!(
            read_all(&[
                at(DOWN, 0.0, 0.0, 1),
                at(BUTTON_PRESS, 0.0, 0.0, 3),
                at(BUTTON_RELEASE, 0.0, 0.0, 1),
                at(UP, 0.0, 0.0, 0),
            ]),
            vec![
                PointerEvent::Pressed(MouseButton::Left),
                PointerEvent::Pressed(MouseButton::Right),
                PointerEvent::Released(MouseButton::Right),
                PointerEvent::Released(MouseButton::Left),
            ]
        );
    }

    /// ボタンを言わない押下 (トラックパッドのタップ) は、動いても離すまで左のまま。
    #[test]
    fn a_press_without_a_button_is_the_left_one_until_it_lifts() {
        assert_eq!(
            read_all(&[at(DOWN, 0.0, 0.0, 0), at(MOVE, 4.0, 0.0, 0), at(UP, 4.0, 0.0, 0)]),
            vec![PointerEvent::Pressed(MouseButton::Left), PointerEvent::Released(MouseButton::Left)]
        );
    }

    /// 上へ 1 刻み = 中身が下へ。横は Android が右、winit が「中身が右へ」なので逆。
    #[test]
    fn a_wheel_notch_scrolls_where_the_pointer_is() {
        let m = Motion { action: SCROLL, x: 3.0, y: 4.0, vscroll: 1.0, hscroll: 1.0, ..Motion::default() };
        assert_eq!(
            Decoder::default().read(&m),
            vec![PointerEvent::Moved { x: 3.0, y: 4.0 }, PointerEvent::Wheel { dx: -1.0, dy: 1.0 }]
        );
    }

    /// トラックパッドの 2 本指は、押下ではなくスクロール。
    #[test]
    fn two_fingers_on_a_trackpad_scroll_and_press_nothing() {
        let swipe = |action, y| Motion { action, y, classification: TWO_FINGER_SWIPE, ..Motion::default() };
        assert_eq!(
            read_all(&[swipe(DOWN, 10.0), swipe(MOVE, 16.0), swipe(MOVE, 20.0), swipe(UP, 20.0)]),
            vec![
                PointerEvent::Glide { dx: 0.0, dy: 0.0, phase: WheelPhase::Started },
                PointerEvent::Glide { dx: 0.0, dy: 6.0, phase: WheelPhase::Moved },
                PointerEvent::Glide { dx: 0.0, dy: 4.0, phase: WheelPhase::Moved },
                PointerEvent::Glide { dx: 0.0, dy: 0.0, phase: WheelPhase::Ended },
            ]
        );
    }

    /// 3 本指・ピンチ (ボタンを言わない `DOWN` で届く) を押下と読まない。
    #[test]
    fn other_trackpad_gestures_press_nothing() {
        let pinch = |action| Motion { action, classification: 5, ..Motion::default() };
        assert_eq!(read_all(&[pinch(DOWN), pinch(MOVE), pinch(UP)]), vec![]);
    }

    /// 押したまま OS に取り上げられても、押しっぱなしにならない。
    #[test]
    fn a_cancelled_press_is_let_go() {
        assert_eq!(
            read_all(&[at(DOWN, 0.0, 0.0, 1), at(CANCEL, 0.0, 0.0, 1), at(HOVER_MOVE, 0.0, 0.0, 0)]),
            vec![PointerEvent::Pressed(MouseButton::Left), PointerEvent::Released(MouseButton::Left)]
        );
    }

    #[test]
    fn meta_state_is_read_as_modifiers() {
        // 左 Ctrl (0x2000) は、どちらかの Ctrl (0x1000) と一緒に立つ。
        let m = modifiers_of(0x1000 | 0x2000 | 0x1);
        assert!(m.ctrl && m.shift && !m.alt && !m.meta);
        assert!(modifiers_of(0x1_0000).meta);
        // NumLock・CapsLock は修飾キーではない。
        assert_eq!(modifiers_of(0x10_0000 | 0x20_0000), Modifiers::default());
    }
}
