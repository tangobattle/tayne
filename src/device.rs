//! What an app asks of the device it runs on: to stay awake ([`Awake`]), and a tap felt under the finger ([`tap`]).
//!
//! On Android also what the app's activity says (`tayne.Activity`, this crate's `android/`): how far the bars and the
//! keyboard reach into the window (`insets`), and what the keyboard types (`type_into`); and the way to its Java
//! (`java`). Its `android_main` calls `attach` first.

#[cfg(android)]
mod android;
#[cfg(ios)]
mod ios;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(android, ios, target_os = "macos")))]
mod none;

#[cfg(android)]
use android as system;
#[cfg(ios)]
use ios as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(not(any(android, ios, target_os = "macos")))]
use none as system;

#[cfg(android)]
pub use android::{Insets, attach, insets, type_into};

#[cfg(android)]
pub use crate::java::java;

/// The device kept awake for as long as this is held, for what must go on without a key or a touch: a game being
/// played on a gamepad, or watched.
///
/// A phone keeps its screen on. A Mac keeps its display on, and gives the app its time though its window is covered
/// or behind others: "App Nap" would delay its timers, and a match there would stall. Elsewhere there is nothing to
/// hold.
///
/// Made and dropped on the window's thread.
pub struct Awake {
    _held: system::Held,
}

impl Awake {
    /// `why`: what goes on, as the system lists it.
    pub fn new(why: &str) -> Awake {
        Awake {
            _held: system::Held::new(why),
        }
    }
}

/// A light tap felt, as a finger presses a button drawn on a phone's screen: called on the window's thread, and not
/// waited for. The system leaves it out where its player turned such feedback off (Android's Touch feedback, iOS's
/// System Haptics). Elsewhere it does nothing.
pub fn tap() {
    system::tap();
}
