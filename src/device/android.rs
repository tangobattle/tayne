//! Android: the app's activity, `tayne.Activity` (this crate's `android/`), which hands over its insets and what the
//! soft keyboard types on Android's main thread, and does what is asked of it there; and the app's window on it.
//!
//! The activity has a window to draw in only while it is in front: Android takes it away as the app goes to the
//! background, and gives a new one when it is back. Slint makes the app's window as soon as its loop runs, and keeps
//! it. So the app's waits for the activity's, and goes with it: hidden at each suspend, which drops it with its OpenGL
//! surface (`SLINT_DESTROY_WINDOW_ON_HIDE`, which the activity sets), and shown at each resume.

use crate::java::java;
use i_slint_backend_winit::winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use i_slint_backend_winit::winit::platform::android::EventLoopBuilderExtAndroid;
pub use i_slint_backend_winit::winit::platform::android::activity::AndroidApp;
use i_slint_backend_winit::{Backend, CustomApplicationHandler, EventResult, SlintEvent};
use jni::objects::{JObject, JString, JValue};
use jni::sys::jint;
use jni::{EnvUnowned, jni_sig, jni_str};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, PlatformError};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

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

static ACTIVITY: OnceLock<AndroidApp> = OnceLock::new();

/// Whether the activity has a window.
static IN_FRONT: AtomicBool = AtomicBool::new(false);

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
    /// The app's.
    static WINDOW: RefCell<Option<WithWindow>> = const { RefCell::new(None) };
}

/// Keep the app's activity, first thing in its `android_main`: for this crate, and for every other that asks
/// ndk-context (anypad, cpal), where android-activity put the application, which has no window.
pub fn attach(activity: AndroidApp) {
    // SAFETY: android-activity set ndk-context before `android_main` began. The VM is the process's, and the activity
    // a global reference GameActivity holds for the app's life.
    unsafe {
        ndk_context::release_android_context();
        ndk_context::initialize_android_context(activity.vm_as_ptr(), activity.activity_as_ptr());
    }
    let _ = ACTIVITY.set(activity);
}

/// Draw Slint's windows on the activity, by winit and FemtoVG: Slint's own selector offers no winit on Android. (On
/// the thread of the app's `android_main`, before its first window.)
pub fn set_platform() -> Result<(), PlatformError> {
    let activity = ACTIVITY.get().ok_or("no activity is attached")?;
    let mut events = EventLoop::<SlintEvent>::with_user_event();
    events.with_android_app(activity.clone());
    let backend = Backend::builder()
        .with_renderer_name("femtovg")
        .with_event_loop_builder(events)
        .with_custom_application_handler(Box::new(Front))
        .build()?;
    slint::platform::set_platform(Box::new(backend)).map_err(|e| PlatformError::Other(e.to_string()))
}

/// Name the app's window, once made: it is shown while the activity is in front, and what the soft keyboard types
/// goes to the field being edited in it. The app shows it once itself, and runs its loop with
/// `slint::run_event_loop_until_quit`, as its going isn't the app's end.
pub fn set_window<T: ComponentHandle + 'static>(window: &T) {
    let window = window.as_weak();
    WINDOW.set(Some(Box::new(move |call| {
        if let Some(window) = window.upgrade() {
            call(window.window());
        }
    })));
}

/// Whether the app is in front, where it has a window to draw in. Its timers run on while it isn't, until Android
/// stops it.
pub fn in_front() -> bool {
    IN_FRONT.load(Ordering::Relaxed)
}

struct Front;

impl Front {
    fn set(&self, on: bool) {
        IN_FRONT.store(on, Ordering::Relaxed);
        WINDOW.with_borrow(|with| {
            let Some(with) = with else { return };
            with(&|window| {
                if window.is_visible() == on {
                    return;
                }
                if let Err(e) = if on { window.show() } else { window.hide() } {
                    log::error!("the window, as the app came or went: {e}");
                }
            });
        });
    }
}

impl CustomApplicationHandler for Front {
    fn resumed(&mut self, _: &ActiveEventLoop) -> EventResult {
        // (Slint makes the window on the activity's once this returns.)
        self.set(true);
        EventResult::Propagate
    }

    fn suspended(&mut self, _: &ActiveEventLoop) -> EventResult {
        self.set(false);
        EventResult::Propagate
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) -> EventResult {
        if in_front() {
            return EventResult::Propagate;
        }
        // (Slint's own would make the window now, with nothing to draw it in: only the wait for its timers.)
        if let Some(next) = slint::platform::duration_until_next_timer_update() {
            event_loop.set_control_flow(ControlFlow::wait_duration(next));
        }
        EventResult::PreventDefault
    }
}

/// The insets as Android last said them: none until it first has. They change without a word from winit, so an app
/// looks at each frame.
pub fn insets() -> Option<Insets> {
    *INSETS.lock().unwrap_or_else(|e| e.into_inner())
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
