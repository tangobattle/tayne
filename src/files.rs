//! The player's files: chosen to be opened, dropped on the page, and saved where the player says.
//!
//! Each system has its own way: a desktop's dialogs; a phone's pickers, and its share sheet or save dialog; a
//! browser's file input, folder dialog and downloads. What was chosen is a [`File`], which is read, or has a path
//! where the system gives it one; where the app keeps it is the app's own business.
//!
//! What waits for the player is a future for the window's thread (`slint::spawn_local`). The dialog is asked for as the
//! function is called, not as the future is first polled: a browser opens one only from a click or a key. An error is
//! a dialog that couldn't be opened, or a file that couldn't be read or written; a player who closed it chose nothing.
//!
//! On Android the APK is built with the Kotlin in this crate's `android/`, and ndk-context has the activity.

use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};

mod stream;
mod wanted;
pub use stream::Stream;

#[cfg(desktop)]
mod desktop;
#[cfg(phone)]
pub(crate) mod phone;
#[cfg(web)]
pub(crate) mod web;
#[cfg(desktop)]
use desktop as system;
#[cfg(phone)]
use phone as system;
#[cfg(web)]
use web as system;

/// What a dialog asks for: its kind in the language shown ("Save files"), and the extensions they may have (any,
/// where none is said).
#[derive(Clone, Copy, Debug)]
pub struct Filter<'a> {
    pub kind: &'a str,
    pub extensions: &'a [&'a str],
}

/// A file the player gave.
pub struct File {
    within: String,
    #[cfg(not(web))]
    at: PathBuf,
    #[cfg(web)]
    at: web_sys::File,
}

impl File {
    #[cfg(not(web))]
    fn at(path: PathBuf) -> File {
        File {
            within: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            at: path,
        }
    }

    pub fn name(&self) -> &str {
        self.within.rsplit('/').next().unwrap_or_default()
    }

    /// Its path in the folder chosen, its parts by `/`; its name, where it was chosen itself.
    pub fn within(&self) -> &str {
        &self.within
    }

    /// Where it is: the player's own file on a desktop, a copy in the app's temporary folder on a phone (the app's to
    /// move or remove: what a run leaves goes in the next). A browser's has no path.
    pub fn path(&self) -> Option<&Path> {
        #[cfg(not(web))]
        return Some(&self.at);
        #[cfg(web)]
        None
    }

    /// What is in it. (A phone's copy is removed.)
    pub async fn read(self) -> io::Result<Vec<u8>> {
        #[cfg(web)]
        return web::read(&self.at).await;
        #[cfg(not(web))]
        {
            let bytes = std::fs::read(&self.at);
            #[cfg(phone)]
            let _ = std::fs::remove_file(&self.at);
            bytes
        }
    }
}

/// A folder the player gave.
pub struct Folder {
    pub name: String,
    /// Where it is, as [`File::path`] has it; a phone's copy holds the files wanted alone.
    pub path: Option<PathBuf>,
    /// The files in it that were wanted.
    pub files: Vec<File>,
}

/// What was dropped on the page.
pub enum Dropped {
    File(File),
    Folder(Folder),
}

/// Whether a folder chosen can be read again by its path at another start: a desktop's can. A phone and a browser
/// hand over its files once, so an app keeps copies of what it needs of them.
pub const FOLDERS_READ_AGAIN: bool = cfg!(desktop);

/// Ask for files to open, one or more: none, if the player chose none.
pub fn open(filter: Filter) -> impl Future<Output = io::Result<Vec<File>>> + use<> {
    system::open(filter)
}

/// Ask for a folder, and find the files at `wanted` in it: paths within it, its folders by name and `*` and `?`
/// standing for any letters and one letter of a file's name (`exe/data/exe?*.dat`), in any case.
pub fn open_folder(wanted: &[&str]) -> impl Future<Output = io::Result<Option<Folder>>> + use<> {
    system::open_folder(wanted.iter().map(|w| w.to_string()).collect())
}

/// Ask where to save `bytes`, as a file named `name`, and save them there: whether they were, as far as the system
/// says. (A phone hands the file over, and a browser downloads it, without a word of what became of it.)
pub fn save(filter: Filter, name: &str, bytes: Vec<u8>) -> impl Future<Output = io::Result<bool>> + use<> {
    #[cfg(desktop)]
    {
        let chosen = choose_save(filter, name, None);
        async move {
            let Some(path) = chosen.await else { return Ok(false) };
            std::fs::write(path, bytes).map(|()| true)
        }
    }
    #[cfg(not(desktop))]
    {
        let _ = filter;
        std::future::ready(send(name, &bytes).map(|()| true))
    }
}

/// Ask where to save a file named `name`, the dialog starting in `folder`: what is saved there is the app's to write.
#[cfg(desktop)]
pub fn choose_save(filter: Filter, name: &str, folder: Option<&Path>) -> impl Future<Output = Option<PathBuf>> + use<> {
    desktop::choose_save(filter, name, folder)
}

/// Ask for a folder, the dialog starting in `from`: what is in it is the app's to read.
#[cfg(desktop)]
pub fn choose_folder(from: Option<&Path>) -> impl Future<Output = Option<PathBuf>> + use<> {
    desktop::choose_folder(from)
}

/// Hand a file over to the player: a phone's to its share sheet or save dialog, a browser's as a download.
#[cfg(not(desktop))]
pub fn send(name: &str, bytes: &[u8]) -> io::Result<()> {
    #[cfg(web)]
    return web::download(name, bytes);
    #[cfg(phone)]
    {
        let path = outgoing(name)?;
        std::fs::write(&path, bytes)?;
        hand_over(&path);
        Ok(())
    }
}

/// Where a file named `name` is made to be handed over ([`hand_over`]): in the app's temporary folder.
#[cfg(phone)]
pub fn outgoing(name: &str) -> io::Result<PathBuf> {
    phone::outgoing(name)
}

/// Hand the file at `path`, made whole, over to the player: iOS's share sheet, or Android's save dialog, which removes
/// it after. From any thread.
#[cfg(phone)]
pub fn hand_over(path: &Path) {
    phone::hand_over(path);
}

/// Hear what is dropped on the page from now on; of a folder, the files at `wanted` ([`open_folder`]). (A desktop's
/// window says what is dropped on it in its own events, winit's `DroppedFile`; nothing is dropped on a phone.)
#[cfg(web)]
pub fn on_drop(wanted: &[&str], dropped: impl FnMut(Vec<Dropped>) + 'static) {
    web::on_drop(wanted, Box::new(dropped));
}
