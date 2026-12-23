//! A phone's pickers and what it hands files over to: iOS's (UIKit) or Android's (its activity, through Kotlin).
//!
//! What is picked is copied into the app's temporary folder, a lot of its own (`tayne/picked/<n>`), whatever thread
//! the system answers on; the future that asked hears it on the window's.

#[cfg(android)]
mod android;
#[cfg(ios)]
mod ios;
#[cfg(android)]
use android as pickers;
#[cfg(ios)]
use ios as pickers;

use super::{File, Filter, Folder};
use futures_channel::oneshot;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once, PoisonError};

#[cfg(feature = "pictures")]
pub use pickers::copy_png;
pub use pickers::copy_text;

/// What was picked, copied: a folder of the app's, and the files in it by their paths there. None: nothing was.
struct Lot {
    dir: PathBuf,
    /// The folder's name, where one was picked.
    name: String,
    files: Vec<String>,
}

type Answer = Result<Option<Lot>, String>;

/// The pickers that are up, by request, and who waits for each.
static ASKED: Mutex<Vec<(u64, oneshot::Sender<Answer>)>> = Mutex::new(Vec::new());

/// The picker of `request` was answered, on any thread.
fn answer(request: u64, answer: Answer) {
    let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(at) = asked.iter().position(|(r, _)| *r == request) {
        // (Nobody may wait for it any more.)
        let _ = asked.remove(at).1.send(answer);
    }
}

/// Lets go of what a picker was up with, once its answer is heard.
struct Up(u64);

impl Drop for Up {
    fn drop(&mut self) {
        pickers::closed(self.0);
    }
}

fn ask(start: impl FnOnce(u64) -> Result<(), String>) -> Pin<Box<dyn Future<Output = io::Result<Option<Lot>>>>> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let request = NEXT.fetch_add(1, Ordering::Relaxed);
    let (tell, told) = oneshot::channel();
    ASKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((request, tell));
    let up = Up(request);
    if let Err(why) = start(request) {
        answer(request, Err(why));
    }
    Box::pin(async move {
        let answered = told.await.unwrap_or(Ok(None));
        drop(up);
        answered.map_err(io::Error::other)
    })
}

impl Lot {
    fn files(&self) -> Vec<File> {
        self.files
            .iter()
            .map(|within| File {
                at: self.dir.join(within),
                within: within.clone(),
            })
            .collect()
    }
}

pub fn open(filter: Filter) -> impl Future<Output = io::Result<Vec<File>>> + use<> {
    let lot = ask(|request| pickers::open(request, filter.extensions));
    async move {
        let files = lot.await?.map(|lot| lot.files()).unwrap_or_default();
        // (Each is in a folder of its own in the lot, as two may have one name.)
        Ok(files.into_iter().map(|file| File::at(file.at)).collect())
    }
}

pub fn open_folder(wanted: Vec<String>) -> impl Future<Output = io::Result<Option<Folder>>> + use<> {
    let lot = ask(|request| pickers::open_folder(request, wanted));
    async move {
        Ok(lot.await?.map(|lot| Folder {
            files: lot.files(),
            path: Some(lot.dir),
            name: lot.name,
        }))
    }
}

/// This crate's folder in the app's temporary one, emptied as it is first asked for of what the last run left.
fn temporary() -> io::Result<PathBuf> {
    static EMPTIED: Once = Once::new();
    let dir = pickers::temporary().map_err(io::Error::other)?.join("tayne");
    EMPTIED.call_once(|| {
        let _ = std::fs::remove_dir_all(&dir);
    });
    Ok(dir)
}

/// The folder `under` this crate's, made.
fn made(under: impl AsRef<Path>) -> io::Result<PathBuf> {
    let dir = temporary()?.join(under);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The folder request `request`'s files are copied into.
fn lot(request: u64) -> io::Result<PathBuf> {
    made(Path::new("picked").join(request.to_string()))
}

pub fn outgoing(name: &str) -> io::Result<PathBuf> {
    Ok(made("outgoing")?.join(name))
}

pub fn hand_over(path: &Path) {
    pickers::hand_over(path.to_path_buf());
}
