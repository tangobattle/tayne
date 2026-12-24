//! iOS: the idle timer off, and the light impact.

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_ui_kit::{UIApplication, UIImpactFeedbackGenerator, UIImpactFeedbackStyle};
use std::cell::OnceCell;

pub struct Held;

impl Held {
    pub fn new(_why: &str) -> Held {
        keep_screen_on(true);
        Held
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        keep_screen_on(false);
    }
}

fn keep_screen_on(on: bool) {
    match MainThreadMarker::new() {
        Some(main) => UIApplication::sharedApplication(main).setIdleTimerDisabled(on),
        None => log::warn!("keeping the screen on: not on the main thread"),
    }
}

thread_local! {
    /// Made once and kept prepared, so the next tap is felt as the finger lands.
    static GENERATOR: OnceCell<Retained<UIImpactFeedbackGenerator>> = const { OnceCell::new() };
}

pub fn tap() {
    let Some(main) = MainThreadMarker::new() else {
        return log::warn!("a tap: not on the main thread");
    };
    GENERATOR.with(|generator| {
        // (`initWithStyle:` is deprecated since iOS 17.5 for the one attached to a view, which winit holds. It still
        // plays.)
        #[allow(deprecated)]
        let generator = generator.get_or_init(|| {
            UIImpactFeedbackGenerator::initWithStyle(
                UIImpactFeedbackGenerator::alloc(main),
                UIImpactFeedbackStyle::Light,
            )
        });
        generator.impactOccurred();
        generator.prepare();
    });
}
