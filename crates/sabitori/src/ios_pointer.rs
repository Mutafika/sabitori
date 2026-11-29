//! iPadOS: a mouse / trackpad as a mouse, not as a finger.
//!
//! winit 0.30's iOS view passes on touches only (`touchesBegan:` …), and says
//! nothing of what made them. So on an iPad, without this module, a mouse is a
//! finger: its click is a tap, its drag scrolls instead of selecting, its right
//! button is a left one, and its wheel — and a trackpad's two-finger scroll,
//! which are no touches at all — do nothing.
//!
//! UIKit tells these apart only to gesture recognizers, so we add four to the
//! winit view, the way [`crate::ios_keyboard`] adds its field:
//!
//! - a watcher ([`PointerWatch`]) that sees each touch before the view does,
//!   and notes the ones a mouse or trackpad made (`UITouchType::IndirectPointer`)
//!   and with which button (`UIEvent.buttonMask`). It never recognizes and
//!   delays nothing; the runtime asks it ([`pointer_touch`]) when winit's
//!   `Touch` for that id comes, and sends the touch the desktop's way
//!   (`press_primary` / `press_secondary` …) instead of as a finger. This only
//!   works if the app's `Info.plist` sets `UIApplicationSupportsIndirectInputEvents`:
//!   without it iPadOS hands a click over as a plain finger touch (`Direct`),
//!   and everything stays as it was.
//! - two pans that take **scroll events only** (`allowedTouchTypes` empty, so
//!   touches go by them untouched): one for a mouse wheel's notches
//!   (`Discrete`), one for a trackpad's glide (`Continuous`) — kept apart so the
//!   runtime knows which it got (`precise`), as winit's `LineDelta` /
//!   `PixelDelta` tell on a desktop;
//! - a hover, for where the pointer is while no button is down (the desktop's
//!   `CursorMoved`).
//!
//! Each carries the keyboard's modifier keys as UIKit saw them then (winit
//! tells none on iOS), so a ⌘-click is one, as on a desktop.
//!
//! The scrolls and hovers are queued here and drained by the runtime each
//! frame. The callbacks run outside winit, so each asks for a redraw — the loop
//! sleeps while there is nothing to draw.

#![cfg(target_os = "ios")]

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_core_foundation::CGPoint;
use objc2_foundation::{NSArray, NSNumber, NSObject, NSObjectProtocol, NSSet};
use objc2_ui_kit::{
    UIEvent, UIEventButtonMask, UIGestureRecognizer, UIGestureRecognizerState, UIHoverGestureRecognizer,
    UIKeyModifierFlags, UIPanGestureRecognizer, UIScrollTypeMask, UITouch, UITouchType, UIView,
};
use sabitori_input::{Modifiers, WheelPhase};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

/// What a recognizer saw, in the view's points (= the runtime's logical px).
#[derive(Debug)]
pub enum PointerEvent {
    /// A scroll step at the pointer `(x, y)`: how far since the last one, in
    /// points, positive = the content follows down / right (a finger's drag;
    /// iPadOS has already applied the natural-scrolling setting). `precise`:
    /// a trackpad (`false`: a mouse wheel's notches).
    Scroll { x: f32, y: f32, dx: f32, dy: f32, precise: bool, phase: WheelPhase, mods: Modifiers },
    /// The pointer is at `(x, y)`, no button down.
    Hover { x: f32, y: f32, mods: Modifiers },
}

/// The mouse button a pointer touch is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Primary,
    Secondary,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<PointerEvent>> = const { RefCell::new(VecDeque::new()) };
    static SHIM: RefCell<Option<Shim>> = const { RefCell::new(None) };
    /// The pan's whole translation at its last step, per kind (`[wheel,
    /// trackpad]`): UIKit gives the total since the gesture began, the runtime
    /// wants the step.
    static LAST: RefCell<[CGPoint; 2]> = const { RefCell::new([CGPoint { x: 0.0, y: 0.0 }; 2]) };
    /// The touches a mouse / trackpad made, by winit's id for them (the
    /// `UITouch`'s address): their button, and where the runtime saw them go
    /// down. In from the watcher, out when the runtime has seen the touch end.
    static TOUCHES: RefCell<HashMap<u64, PointerTouch>> = RefCell::new(HashMap::new());
    /// The modifier keys at the last touch down (a finger's or a pointer's).
    static TOUCH_MODS: Cell<Modifiers> = Cell::new(Modifiers::default());
}

/// UIKit's modifier flags as the runtime's.
fn modifiers_of(flags: UIKeyModifierFlags) -> Modifiers {
    Modifiers {
        shift: flags.contains(UIKeyModifierFlags::Shift),
        ctrl: flags.contains(UIKeyModifierFlags::Control),
        alt: flags.contains(UIKeyModifierFlags::Alternate),
        meta: flags.contains(UIKeyModifierFlags::Command),
    }
}

/// A touch a mouse / trackpad made.
struct PointerTouch {
    button: Button,
    /// Where the runtime saw it go down (`None` until then).
    down_at: Option<(f32, f32)>,
}

struct Shim {
    /// Kept alive: a recognizer holds its target weakly. The recognizers
    /// themselves are the view's.
    _target: Retained<PointerTarget>,
    window: Arc<Window>,
    view: Retained<UIView>,
}

fn request_redraw() {
    SHIM.with(|slot| {
        if let Some(shim) = slot.borrow().as_ref() {
            shim.window.request_redraw();
        }
    });
}

fn push(ev: PointerEvent) {
    QUEUE.with(|q| q.borrow_mut().push_back(ev));
    request_redraw();
}

/// The view the recognizers sit on, for their points.
fn host_view() -> Option<Retained<UIView>> {
    SHIM.with(|slot| slot.borrow().as_ref().map(|s| s.view.clone()))
}

/// `UIGestureRecognizer.state` (objc2 leaves the getter out: UIKit declares
/// it again, writable, for subclasses).
fn state_of(recognizer: &UIGestureRecognizer) -> UIGestureRecognizerState {
    unsafe { msg_send![recognizer, state] }
}

fn on_scroll(pan: &UIPanGestureRecognizer, precise: bool) {
    let Some(view) = host_view() else { return };
    let at = pan.locationInView(Some(&view));
    let total = pan.translationInView(Some(&view));
    let slot = usize::from(precise);
    let phase = match state_of(pan) {
        UIGestureRecognizerState::Began => WheelPhase::Started,
        UIGestureRecognizerState::Changed => WheelPhase::Moved,
        UIGestureRecognizerState::Ended => WheelPhase::Ended,
        UIGestureRecognizerState::Cancelled | UIGestureRecognizerState::Failed => WheelPhase::Cancelled,
        _ => return,
    };
    // The step since the last call. A gesture that ends leaves nothing, so the
    // next one counts from zero.
    let (dx, dy) = LAST.with(|l| {
        let mut l = l.borrow_mut();
        let prev = l[slot];
        let done = matches!(phase, WheelPhase::Ended | WheelPhase::Cancelled);
        l[slot] = if done { CGPoint { x: 0.0, y: 0.0 } } else { total };
        ((total.x - prev.x) as f32, (total.y - prev.y) as f32)
    });
    let mods = modifiers_of(pan.modifierFlags());
    push(PointerEvent::Scroll { x: at.x as f32, y: at.y as f32, dx, dy, precise, phase, mods });
}

/// The watcher's `touchesBegan:`: note which new touches are a pointer's, and
/// forget any older note under the same id (a finger's touch may get the
/// address of a pointer's that is gone).
fn note_touches(touches: &NSSet<UITouch>, event: &UIEvent) {
    TOUCH_MODS.set(modifiers_of(event.modifierFlags()));
    let mask = event.buttonMask();
    // Only the right button: a secondary click. Anything else (the left, or no
    // button — a trackpad's tap-to-click) is the primary.
    let button = if mask.contains(UIEventButtonMask::Secondary) && !mask.contains(UIEventButtonMask::Primary) {
        Button::Secondary
    } else {
        Button::Primary
    };
    TOUCHES.with(|t| {
        let mut t = t.borrow_mut();
        for touch in touches.iter() {
            let id = Retained::as_ptr(&touch) as u64;
            if touch.r#type() == UITouchType::IndirectPointer {
                t.insert(id, PointerTouch { button, down_at: None });
            } else {
                t.remove(&id);
            }
        }
    });
}

/// Is winit's touch `id` a mouse's / trackpad's, and which button?
pub(crate) fn pointer_touch(id: u64) -> Option<Button> {
    TOUCHES.with(|t| t.borrow().get(&id).map(|p| p.button))
}

/// The modifier keys when the last touch went down (winit's `Touch` that
/// follows is that touch).
pub(crate) fn touch_modifiers() -> Modifiers {
    TOUCH_MODS.get()
}

/// The runtime saw pointer touch `id` go down at `(x, y)`. Hovers queued
/// before it are stale now (they'd move the pointer back mid-press), so they go.
pub(crate) fn pressed_at(id: u64, x: f32, y: f32) {
    TOUCHES.with(|t| {
        if let Some(p) = t.borrow_mut().get_mut(&id) {
            p.down_at = Some((x, y));
        }
    });
    QUEUE.with(|q| q.borrow_mut().retain(|e| !matches!(e, PointerEvent::Hover { .. })));
}

/// The runtime is done with pointer touch `id` (it ended, or it went the
/// finger's way). Where it went down, if the runtime saw that.
pub(crate) fn forget(id: u64) -> Option<(f32, f32)> {
    TOUCHES.with(|t| t.borrow_mut().remove(&id).and_then(|p| p.down_at))
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SabitoriPointerTarget"]
    struct PointerTarget;

    unsafe impl NSObjectProtocol for PointerTarget {}

    impl PointerTarget {
        #[unsafe(method(wheel:))]
        fn wheel(&self, pan: &UIPanGestureRecognizer) {
            on_scroll(pan, false);
        }

        #[unsafe(method(trackpad:))]
        fn trackpad(&self, pan: &UIPanGestureRecognizer) {
            on_scroll(pan, true);
        }

        #[unsafe(method(hover:))]
        fn hover(&self, hover: &UIHoverGestureRecognizer) {
            if !matches!(state_of(hover), UIGestureRecognizerState::Began | UIGestureRecognizerState::Changed) {
                return;
            }
            let Some(view) = host_view() else { return };
            let at = hover.locationInView(Some(&view));
            let mods = modifiers_of(hover.modifierFlags());
            push(PointerEvent::Hover { x: at.x as f32, y: at.y as f32, mods });
        }
    }
);

impl PointerTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

define_class!(
    /// Sees every touch of the view first and notes the pointer's
    /// ([`note_touches`]). Never recognizes, so it cancels and delays nothing.
    #[unsafe(super(UIGestureRecognizer, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SabitoriPointerWatch"]
    struct PointerWatch;

    unsafe impl NSObjectProtocol for PointerWatch {}

    impl PointerWatch {
        #[unsafe(method(touchesBegan:withEvent:))]
        fn touches_began(&self, touches: &NSSet<UITouch>, event: &UIEvent) {
            note_touches(touches, event);
            let _: () = unsafe { msg_send![super(self), touchesBegan: touches, withEvent: event] };
        }
    }
);

impl PointerWatch {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let watch: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), init] };
        watch.setCancelsTouchesInView(false);
        watch.setDelaysTouchesBegan(false);
        watch.setDelaysTouchesEnded(false);
        watch
    }
}

/// A pan that takes the given scroll events and no touches.
fn scroll_pan(
    mtm: MainThreadMarker,
    target: &AnyObject,
    action: objc2::runtime::Sel,
    kinds: UIScrollTypeMask,
) -> Retained<UIPanGestureRecognizer> {
    let pan = unsafe { UIPanGestureRecognizer::initWithTarget_action(mtm.alloc(), Some(target), Some(action)) };
    pan.setAllowedScrollTypesMask(kinds);
    // No touch types: fingers and a mouse's clicks pass by it to winit as
    // before. Scroll events are no touches, so they still come.
    pan.setAllowedTouchTypes(&NSArray::<NSNumber>::new());
    pan.setCancelsTouchesInView(false);
    pan
}

/// Add the recognizers to the winit `UIView`, once. Idempotent — safe to call
/// every frame. No-op off the main thread or before the window has a UIKit
/// handle.
pub fn ensure_attached(window: &Arc<Window>) {
    SHIM.with(|slot| {
        if slot.borrow().is_some() {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else { return };
        let Ok(handle) = window.window_handle() else { return };
        let ui_view_ptr = match handle.as_raw() {
            RawWindowHandle::UiKit(h) => h.ui_view.as_ptr(),
            _ => return,
        };
        // SAFETY: winit's handle points at its live `WinitUIView`; retaining
        // keeps it alive as long as this shim.
        let Some(view) = (unsafe { Retained::retain(ui_view_ptr.cast::<UIView>()) }) else { return };
        let target = PointerTarget::new(mtm);
        let target_obj: &AnyObject = &target;
        let wheel = scroll_pan(mtm, target_obj, sel!(wheel:), UIScrollTypeMask::Discrete);
        let trackpad = scroll_pan(mtm, target_obj, sel!(trackpad:), UIScrollTypeMask::Continuous);
        let hover = unsafe {
            UIHoverGestureRecognizer::initWithTarget_action(mtm.alloc(), Some(target_obj), Some(sel!(hover:)))
        };
        view.addGestureRecognizer(&PointerWatch::new(mtm));
        view.addGestureRecognizer(&wheel);
        view.addGestureRecognizer(&trackpad);
        view.addGestureRecognizer(&hover);
        *slot.borrow_mut() = Some(Shim { _target: target, window: Arc::clone(window), view });
    });
}

/// Drain what the recognizers queued (FIFO). Collected first so the
/// runtime's routing can't re-enter the borrow.
pub fn drain() -> Vec<PointerEvent> {
    QUEUE.with(|q| q.borrow_mut().drain(..).collect())
}
