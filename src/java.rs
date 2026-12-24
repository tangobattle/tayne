//! Android's Java, called from native code.

use jni::Env;
use jni::objects::JObject;

/// `call` run with Java's environment (this thread attached to the VM, for as long as it lives) and the activity (an
/// `android.app.Activity`, which is a `Context`): ndk-context's, which the app sets as it starts (its
/// `android_main`). What Java threw, or what went wrong, is the error, said.
pub fn java<T>(call: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>) -> Result<T, String> {
    let context = ndk_context::android_context();
    // SAFETY: the process's VM, valid for its life.
    let vm = unsafe { jni::JavaVM::from_raw(context.vm().cast()) };
    vm.attach_current_thread(|env| {
        // SAFETY: GameActivity holds the activity as a global reference for the app's life.
        let activity = unsafe { JObject::from_raw(env, context.context().cast()) };
        call(env, &activity)
    })
    .map_err(|e: jni::errors::Error| e.to_string())
}
