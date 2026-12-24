//! Android: the app's activity, `tayne.Activity` (this crate's `android/`), which hands over its insets and what the
//! soft keyboard types on Android's main thread, and does what is asked of it there.

use crate::java::java;
use jni::objects::{JObject, JString, JValue};
use jni::sys::jint;
use jni::{EnvUnowned, jni_sig, jni_str};
use slint::ComponentHandle;
use slint::platform::{Key, WindowEvent};
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Mutex;

/// How far the system reaches into the window, in its pixels: the bars and cutouts from each side, and the soft
/// keyboard from its foot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Insets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub keyboard: i32,
}

static INSETS: Mutex<Option<Insets>> = Mutex::new(None);

/// What the soft keyboard typed, in order, until the window's thread has it.
static TYPED: Mutex<Vec<Typed>> = Mutex::new(Vec::new());

/// An edit of the field being typed in: this many letters erased before the cursor and after it, then `text` typed.
struct Typed {
    before: u32,
    after: u32,
    text: String,
}

/// Calls what it is given with the window, if there still is one.
type WithWindow = Box<dyn Fn(&dyn Fn(&slint::Window))>;

thread_local! {
    /// The window typed into.
    static WINDOW: RefCell<Option<WithWindow>> = const { RefCell::new(None) };
}

/// Say which activity is the app's, first thing in its `android_main`: to this crate, and to every other that asks
/// ndk-context (anypad, cpal), where android-activity put the application, which has no window.
///
/// # Safety
///
/// `vm` is the process's Java VM, and `activity` a global reference to its activity, held for the app's life; and no
/// other thread asks ndk-context yet.
pub unsafe fn attach(vm: *mut c_void, activity: *mut c_void) {
    // SAFETY: as the caller says; android-activity set ndk-context before `android_main` began.
    unsafe {
        ndk_context::release_android_context();
        ndk_context::initialize_android_context(vm, activity);
    }
}

/// The insets as Android last said them: none until it first has. They change without a word from winit, so an app
/// looks at each frame.
pub fn insets() -> Option<Insets> {
    *INSETS.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the soft keyboard types from here on goes to the field being edited in `window`. (On its thread.)
pub fn type_into<T: ComponentHandle + 'static>(window: &T) {
    let window = window.as_weak();
    WINDOW.set(Some(Box::new(move |call| {
        if let Some(window) = window.upgrade() {
            call(window.window());
        }
    })));
}

/// `Activity.insets`, whenever they change.
#[unsafe(no_mangle)]
extern "system" fn Java_tayne_Activity_insets<'local>(
    _env: EnvUnowned<'local>,
    _activity: JObject<'local>,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
    keyboard: jint,
) {
    *INSETS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Insets {
        left,
        top,
        right,
        bottom,
        keyboard,
    });
}

/// `Activity.typed`: the soft keyboard's edit, kept for the window's thread, which this wakes.
#[unsafe(no_mangle)]
extern "system" fn Java_tayne_Activity_typed<'local>(
    mut env: EnvUnowned<'local>,
    _activity: JObject<'local>,
    before: jint,
    text: JString<'local>,
    after: jint,
) {
    let text = env
        .with_env(|env| text.try_to_string(env))
        .resolve::<jni::errors::LogErrorAndDefault>();
    TYPED.lock().unwrap_or_else(|e| e.into_inner()).push(Typed {
        before: before.max(0) as u32,
        after: after.max(0) as u32,
        text,
    });
    if let Err(e) = slint::invoke_from_event_loop(type_in) {
        log::warn!("what the keyboard typed was lost: {e}");
    }
}

/// Type what the keyboard did, in order, as Slint's own keys: an input method's text has none of the window's.
fn type_in() {
    let edits = std::mem::take(&mut *TYPED.lock().unwrap_or_else(|e| e.into_inner()));
    WINDOW.with_borrow(|with| {
        let Some(with) = with else { return };
        with(&|window| {
            let press = |text: slint::SharedString| {
                window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                window.dispatch_event(WindowEvent::KeyReleased { text });
            };
            for edit in &edits {
                for _ in 0..edit.before {
                    press(Key::Backspace.into());
                }
                for _ in 0..edit.after {
                    press(Key::Delete.into());
                }
                if !edit.text.is_empty() {
                    press(edit.text.as_str().into());
                }
            }
        });
    });
}

pub struct Held;

impl Held {
    pub fn new(_why: &str) -> Held {
        keep_awake(true);
        Held
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        keep_awake(false);
    }
}

/// (Not android-activity's `set_window_flags`: called from the app's loop, it waits for itself.)
fn keep_awake(on: bool) {
    let kept = java(|env, activity| {
        env.call_method(activity, jni_str!("keepAwake"), jni_sig!("(Z)V"), &[JValue::Bool(on)])?;
        Ok(())
    });
    if let Err(e) = kept {
        log::warn!("keeping the screen on: {e}");
    }
}

pub fn tap() {
    let tapped = java(|env, activity| {
        env.call_method(activity, jni_str!("tap"), jni_sig!("()V"), &[])?;
        Ok(())
    });
    if let Err(e) = tapped {
        log::warn!("a tap: {e}");
    }
}
