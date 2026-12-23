//! Android's pickers, save dialog and clipboard: the system's own, started by `tayne.Files` (this crate's `android/`),
//! whose answers come through the native methods registered here, on Java's threads.
//!
//! Files picked are copied into their lot through the content resolver (`Files.copy`), on a thread of their own; a
//! folder's files are listed as deep as the deepest wanted path, and those wanted copied the same way. What is handed
//! over goes to the save dialog, and is copied to where the player says. A picker filters by MIME type, which these
//! files have none of, so it offers any file.

#[cfg(feature = "pictures")]
use super::made;
use super::{Lot, answer, lot};
use crate::files::wanted::{depth, is_wanted};
use jni::objects::{JClass, JObject, JString, JValue};
use jni::sys::jlong;
use jni::{Env, EnvUnowned, NativeMethod, jni_sig, jni_str};
use std::path::PathBuf;
use std::sync::Mutex;

/// The folders asked for: each request's wanted paths, until its listing comes.
static FOLDERS: Mutex<Vec<(u64, Vec<String>)>> = Mutex::new(Vec::new());

/// The answer to `request` is heard, or no longer waited for.
pub fn closed(request: u64) {
    FOLDERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(r, _)| *r != request);
}

pub fn temporary() -> Result<PathBuf, String> {
    java(|env, activity| {
        let dir = env
            .call_method(activity, jni_str!("getCacheDir"), jni_sig!("()Ljava/io/File;"), &[])?
            .l()?;
        let path = env
            .call_method(&dir, jni_str!("getAbsolutePath"), jni_sig!("()Ljava/lang/String;"), &[])?
            .l()?;
        let path = env.cast_local::<JString>(path)?;
        Ok(PathBuf::from(path.try_to_string(env)?))
    })
}

pub fn open(request: u64, _extensions: &[&str]) -> Result<(), String> {
    java(|env, activity| {
        let class = helper(env, activity)?;
        let asked = [JValue::Object(activity), JValue::Long(request as jlong)];
        env.call_static_method(&class, jni_str!("open"), jni_sig!("(Landroid/app/Activity;J)V"), &asked)?;
        Ok(())
    })
}

pub fn open_folder(request: u64, wanted: Vec<String>) -> Result<(), String> {
    let deep = depth(&wanted) as i32;
    FOLDERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((request, wanted));
    java(|env, activity| {
        let class = helper(env, activity)?;
        let asked = [
            JValue::Object(activity),
            JValue::Long(request as jlong),
            JValue::Int(deep),
        ];
        env.call_static_method(
            &class,
            jni_str!("openFolder"),
            jni_sig!("(Landroid/app/Activity;JI)V"),
            &asked,
        )?;
        Ok(())
    })
}

/// Call one of `Files`' functions of a string.
fn tell(name: &'static jni::strings::JNIStr, text: &str) -> Result<(), String> {
    java(|env, activity| {
        let class = helper(env, activity)?;
        let text = env.new_string(text)?;
        let told = [JValue::Object(activity), JValue::Object(&text)];
        env.call_static_method(
            &class,
            name,
            jni_sig!("(Landroid/app/Activity;Ljava/lang/String;)V"),
            &told,
        )?;
        Ok(())
    })
}

/// The file at `path` to the save dialog; it is removed once copied, or once the dialog is closed.
pub fn hand_over(path: PathBuf) {
    if let Err(why) = tell(jni_str!("save"), &path.to_string_lossy()) {
        log::warn!("handing over {}: {why}", path.display());
    }
}

pub fn copy_text(text: &str) -> Result<(), String> {
    tell(jni_str!("copyText"), text)
}

/// (The clipboard has a picture as a file that others may read, through the app's `FileProvider`.)
#[cfg(feature = "pictures")]
pub fn copy_png(png: &[u8]) -> Result<(), String> {
    let file = made("clipboard").map_err(|e| e.to_string())?.join("picture.png");
    std::fs::write(&file, png).map_err(|e| e.to_string())?;
    tell(jni_str!("copyImage"), &file.to_string_lossy())
}

/// `call` run with Java's environment (this thread attached to the VM, for as long as it lives) and the activity (an
/// `android.app.Activity`, which is a `Context`): ndk-context's, which the app sets as it starts (its
/// `android_main`). What Java threw, or what went wrong, is the error, said.
fn java<T>(call: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>) -> Result<T, String> {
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

/// `Files`, by the activity's class loader (a native thread's `FindClass` sees only the system's classes),
/// its native methods registered (the library is the activity's, loaded natively, which Java's lookup by name
/// doesn't search).
fn helper<'local>(env: &mut Env<'local>, activity: &JObject) -> jni::errors::Result<JClass<'local>> {
    let loader = env
        .call_method(
            activity,
            jni_str!("getClassLoader"),
            jni_sig!("()Ljava/lang/ClassLoader;"),
            &[],
        )?
        .l()?;
    let name = env.new_string("tayne.Files")?;
    let class = env
        .call_method(
            &loader,
            jni_str!("loadClass"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
            &[JValue::Object(&name)],
        )?
        .l()?;
    let class = env.cast_local::<JClass>(class)?;
    // SAFETY: each function's parameters are what its signature says: (JNIEnv*, jclass, jlong, and a jstring or two).
    unsafe {
        env.register_native_methods(
            &class,
            &[
                NativeMethod::from_raw_parts(
                    jni_str!("picked"),
                    jni_str!("(JLjava/lang/String;)V"),
                    picked as *mut std::ffi::c_void,
                ),
                NativeMethod::from_raw_parts(
                    jni_str!("listed"),
                    jni_str!("(JLjava/lang/String;Ljava/lang/String;)V"),
                    listed as *mut std::ffi::c_void,
                ),
            ],
        )?;
    }
    Ok(class)
}

/// `Files.picked`: the files picked (none: none were).
extern "system" fn picked<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    request: jlong,
    listing: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        if listing.is_null() {
            answer(request as u64, Ok(None));
        } else {
            // (Each in a folder of its own, as two may have one name.)
            let files = lines(&listing.try_to_string(env)?).into_iter().enumerate();
            read_in(
                request as u64,
                String::new(),
                files.map(|(at, (name, uri))| (format!("{at}/{name}"), uri)).collect(),
            );
        }
        Ok(())
    })
    .resolve::<jni::errors::LogErrorAndDefault>();
}

/// `Files.listed`: the files of the folder picked (none: none was).
extern "system" fn listed<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    request: jlong,
    name: JString<'local>,
    listing: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let request = request as u64;
        let wanted = {
            let mut folders = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
            let at = folders.iter().position(|(r, _)| *r == request);
            at.map(|at| folders.remove(at).1)
        };
        match (wanted, listing.is_null()) {
            (Some(wanted), false) => {
                let files = lines(&listing.try_to_string(env)?)
                    .into_iter()
                    .filter(|(path, _)| is_wanted(path, &wanted))
                    .collect();
                read_in(request, name.try_to_string(env)?, files);
            }
            _ => answer(request, Ok(None)),
        }
        Ok(())
    })
    .resolve::<jni::errors::LogErrorAndDefault>();
}

/// A listing's lines: each a path (or name) and its document's URI.
fn lines(listing: &str) -> Vec<(String, String)> {
    listing
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(path, uri)| (path.to_string(), uri.to_string()))
        .collect()
}

/// `files` (their paths in the lot, and their documents) copied into request `request`'s lot, on a thread of its own.
fn read_in(request: u64, name: String, files: Vec<(String, String)>) {
    let reading = std::thread::Builder::new().name("tayne-picked".into()).spawn(move || {
        answer(request, copied(request, name, files).map(Some));
    });
    if let Err(why) = reading {
        answer(request, Err(why.to_string()));
    }
}

fn copied(request: u64, name: String, files: Vec<(String, String)>) -> Result<Lot, String> {
    let dir = lot(request).map_err(|e| e.to_string())?;
    let mut lot = Lot {
        dir,
        name,
        files: Vec::new(),
    };
    for (within, uri) in files {
        // (Names are the documents' own: none may lead out of the lot.)
        if within
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        {
            continue;
        }
        let to = lot.dir.join(&within);
        std::fs::create_dir_all(to.parent().unwrap_or(&lot.dir)).map_err(|e| e.to_string())?;
        java(|env, activity| {
            let class = helper(env, activity)?;
            let (uri, to) = (env.new_string(&uri)?, env.new_string(to.to_string_lossy())?);
            let asked = [JValue::Object(activity), JValue::Object(&uri), JValue::Object(&to)];
            let signature = jni_sig!("(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V");
            env.call_static_method(&class, jni_str!("copy"), signature, &asked)?;
            Ok(())
        })
        .map_err(|why| format!("copying {within}: {why}"))?;
        lot.files.push(within);
    }
    Ok(lot)
}
