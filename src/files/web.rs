//! A browser's file input, folder dialog (`showDirectoryPicker`), drops and downloads. A file written as it is made
//! ([`Writing`]) is made in the page's own storage, by the page's main thread, and downloaded once whole.

use super::stream::Ending;
use super::wanted::{is_wanted, leads_to};
use super::{Dropped, Filter, Folder};
use std::cell::RefCell;
use std::future::Future;
use std::io;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use wasm_bindgen::prelude::*;
use web_sys::{
    Blob, FileSystemDirectoryEntry, FileSystemDirectoryHandle, FileSystemFileEntry, FileSystemFileHandle,
    FileSystemWritableFileStream,
};

fn window() -> Result<web_sys::Window, JsValue> {
    web_sys::window().ok_or_else(|| js_sys::Error::new("the page has no window").into())
}

fn document() -> Result<web_sys::Document, JsValue> {
    window()?
        .document()
        .ok_or_else(|| js_sys::Error::new("the page has no document").into())
}

/// What `promise` gives, as a `T`.
async fn awaited<T: JsCast>(promise: js_sys::Promise) -> Result<T, JsValue> {
    promise.await?.dyn_into()
}

/// A promise kept once `ms` milliseconds have passed.
fn sleep(ms: i32) -> js_sys::Promise {
    js_sys::Promise::new(&mut |kept, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&kept, ms);
        }
    })
}

/// `bytes` copied out of the shared memory: the browser takes no view of it.
fn copied(bytes: &[u8]) -> js_sys::Uint8Array {
    let copy = js_sys::Uint8Array::new_with_length(bytes.len() as u32);
    copy.copy_from(bytes);
    copy
}

/// `blob` handed over as a download named `name`.
fn hand_over_blob(blob: &Blob, name: &str) -> Result<(), JsValue> {
    let url = web_sys::Url::create_object_url_with_blob(blob)?;
    let a: web_sys::HtmlAnchorElement = document()?.create_element("a")?.unchecked_into();
    a.set_href(&url);
    a.set_download(name);
    a.click();
    // (Let go once the download is long begun.)
    let revoke = Closure::once_into_js(move || {
        let _ = web_sys::Url::revoke_object_url(&url);
    });
    window()?.set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 60_000)?;
    Ok(())
}

/// What a browser threw, said.
fn error(why: JsValue) -> io::Error {
    io::Error::other(
        why.dyn_ref::<js_sys::Error>()
            .map_or_else(|| format!("{why:?}"), |e| String::from(e.to_string())),
    )
}

/// What the player chose; none, where they closed the dialog (an `AbortError`).
fn chosen<T>(given: Result<T, JsValue>) -> io::Result<Option<T>> {
    match given {
        Err(why) if why.dyn_ref::<js_sys::Error>().is_some_and(|e| e.name() == "AbortError") => Ok(None),
        given => given.map(Some).map_err(error),
    }
}

pub async fn read(file: &web_sys::File) -> io::Result<Vec<u8>> {
    let buffer: js_sys::ArrayBuffer = awaited(file.array_buffer()).await.map_err(error)?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

fn given(within: String, at: web_sys::File) -> super::File {
    super::File { within, at }
}

/// A folder the player gave: picked in the folder dialog (its handle), or dropped on the page (its entry, the File
/// and Directory Entries API's: the one every browser has for drops).
enum Source {
    Picked(FileSystemDirectoryHandle),
    Dropped(FileSystemDirectoryEntry),
}

/// What is in a folder given: a folder, or a file (a handle or an entry, as its folder's).
enum Item {
    Folder(Source),
    PickedFile(FileSystemFileHandle),
    DroppedFile(FileSystemFileEntry),
}

impl Source {
    /// What is in it, by name.
    async fn list(&self) -> Result<Vec<(String, Item)>, JsValue> {
        let mut out = Vec::new();
        match self {
            Source::Picked(dir) => {
                let handles = dir.values();
                loop {
                    let next: js_sys::IteratorNext = handles.next()?.await?.unchecked_into();
                    if next.done() {
                        break;
                    }
                    let handle: web_sys::FileSystemHandle = next.value().unchecked_into();
                    let item = match handle.kind() {
                        web_sys::FileSystemHandleKind::Directory => {
                            Item::Folder(Source::Picked(handle.clone().unchecked_into()))
                        }
                        web_sys::FileSystemHandleKind::File => Item::PickedFile(handle.clone().unchecked_into()),
                        _ => continue,
                    };
                    out.push((handle.name(), item));
                }
            }
            // (Its entries come in batches, till one is empty.)
            Source::Dropped(dir) => {
                let reader = dir.create_reader();
                loop {
                    let batch = js_sys::Promise::new(&mut |kept, failed| {
                        if let Err(why) = reader.read_entries_with_callback_and_callback(&kept, &failed) {
                            let _ = failed.call1(&JsValue::NULL, &why);
                        }
                    });
                    let batch: js_sys::Array = awaited(batch).await?;
                    if batch.length() == 0 {
                        break;
                    }
                    for entry in batch.iter() {
                        let entry: web_sys::FileSystemEntry = entry.unchecked_into();
                        let item = if entry.is_directory() {
                            Item::Folder(Source::Dropped(entry.clone().unchecked_into()))
                        } else if entry.is_file() {
                            Item::DroppedFile(entry.clone().unchecked_into())
                        } else {
                            continue;
                        };
                        out.push((entry.name(), item));
                    }
                }
            }
        }
        Ok(out)
    }
}

/// The browser's file of a file handle or entry.
async fn file_of(item: &Item) -> Result<Option<web_sys::File>, JsValue> {
    Ok(match item {
        Item::PickedFile(handle) => Some(awaited(handle.get_file()).await?),
        Item::DroppedFile(entry) => Some(
            awaited(js_sys::Promise::new(&mut |kept, failed| {
                entry.file_with_callback_and_callback(&kept, &failed)
            }))
            .await?,
        ),
        Item::Folder(_) => None,
    })
}

/// The files of `folder` at `wanted` (`super::wanted`'s paths), by their paths in it. Only the folders on the way to
/// one are looked in.
async fn wanted_files(folder: Source, wanted: &[String]) -> Result<Vec<super::File>, JsValue> {
    let mut out = Vec::new();
    let mut folders = vec![(String::new(), folder)];
    while let Some((at, folder)) = folders.pop() {
        for (name, item) in folder.list().await? {
            let path = if at.is_empty() { name } else { format!("{at}/{name}") };
            match item {
                Item::Folder(sub) if leads_to(&path, wanted) => folders.push((path, sub)),
                Item::Folder(_) => {}
                file if is_wanted(&path, wanted) => out.extend(file_of(&file).await?.map(|f| given(path, f))),
                _ => {}
            }
        }
    }
    Ok(out)
}

/// The files picked in a file input, `extensions` theirs: once picked (none if the player cancels). The input is
/// clicked at once: the dialog wants the click that asks for it.
fn pick_files(extensions: &[&str]) -> Result<impl Future<Output = Result<Vec<super::File>, JsValue>> + use<>, JsValue> {
    let input: web_sys::HtmlInputElement = document()?.create_element("input")?.unchecked_into();
    input.set_type("file");
    input.set_multiple(true);
    if !extensions.is_empty() {
        input.set_accept(&extensions.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(","));
    }
    // (Its change, or its cancel: whichever comes.)
    let chosen = js_sys::Promise::new(&mut |kept, _| {
        let _ = input.add_event_listener_with_callback("change", &kept);
        let _ = input.add_event_listener_with_callback("cancel", &kept);
    });
    input.click();
    Ok(async move {
        chosen.await?;
        let files = input.files().map(|list| {
            (0..list.length())
                .filter_map(|i| list.get(i))
                .map(|f| given(f.name(), f))
                .collect()
        });
        Ok(files.unwrap_or_default())
    })
}

/// The folder picked in the folder dialog (`showDirectoryPicker`), to read: asked at once, as the dialog wants.
fn pick_folder() -> Result<js_sys::Promise<FileSystemDirectoryHandle>, JsValue> {
    let window = window()?;
    if !js_sys::Reflect::has(&window, &"showDirectoryPicker".into())? {
        return Err(js_sys::Error::new("this browser has no folder dialog (showDirectoryPicker)").into());
    }
    let options = web_sys::DirectoryPickerOptions::new();
    options.set_mode(web_sys::FileSystemPermissionMode::Read);
    window.show_directory_picker_with_options(&options)
}

/// A file made in the page's own storage, to be written as it comes: in a folder of its own, out of the app's kept
/// files (`.making`, which a page that keeps its files there empties as it starts). One at a time, each in the last's
/// place: the last's download is long done by the time another is whole.
async fn make_file() -> Result<(FileSystemFileHandle, FileSystemWritableFileStream), JsValue> {
    let root: FileSystemDirectoryHandle = awaited(window()?.navigator().storage().get_directory()).await?;
    let made = web_sys::FileSystemGetDirectoryOptions::new();
    made.set_create(true);
    let dir: FileSystemDirectoryHandle = awaited(root.get_directory_handle_with_options(".making", &made)).await?;
    let made = web_sys::FileSystemGetFileOptions::new();
    made.set_create(true);
    let handle: FileSystemFileHandle = awaited(dir.get_file_handle_with_options("file", &made)).await?;
    let writable = awaited(handle.create_writable()).await?;
    Ok((handle, writable))
}

/// The file made (`handle`'s), handed over as a download named `name`: `head`, then what was written (read as it
/// downloads).
async fn hand_over(handle: &FileSystemFileHandle, head: &[u8], name: &str) -> Result<(), JsValue> {
    let file: Blob = awaited(handle.get_file()).await?;
    // (Parts of either kind: a Blob takes both.)
    let blob = Blob::new_with_blob_sequence(&js_sys::Array::of2(&copied(head), &file))?;
    hand_over_blob(&blob, name)
}

/// A file being written as it is made: what is written waits in a queue the page's main thread writes ([`pump`]).
pub struct Writing {
    shared: Arc<Shared>,
}

struct Shared {
    name: String,
    state: Mutex<State>,
}

impl Shared {
    /// (A page's main thread may not sleep for a lock, so it is tried until it is free: it is held for a moment.)
    fn state(&self) -> MutexGuard<'_, State> {
        loop {
            match self.state.try_lock() {
                Ok(state) => return state,
                Err(TryLockError::Poisoned(state)) => return state.into_inner(),
                Err(TryLockError::WouldBlock) => std::hint::spin_loop(),
            }
        }
    }
}

#[derive(Default)]
struct State {
    /// Bytes waiting to be written, and how many.
    queue: std::collections::VecDeque<Vec<u8>>,
    queued: usize,
    /// What goes before what is written, once it is whole.
    head: Vec<u8>,
    ended: Option<Ending>,
    failed: Option<String>,
}

impl Writing {
    /// A file made in the page's storage, to be downloaded once whole.
    pub async fn at(path: &Path) -> io::Result<Writing> {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (handle, writable) = make_file().await.map_err(error)?;
        let shared = Arc::new(Shared {
            name,
            state: Mutex::default(),
        });
        wasm_bindgen_futures::spawn_local(pump(shared.clone(), handle, writable));
        Ok(Writing { shared })
    }

    pub fn send(&mut self, bytes: Vec<u8>) -> io::Result<()> {
        let mut state = self.shared.state();
        if let Some(why) = &state.failed {
            return Err(io::Error::other(why.clone()));
        }
        state.queued += bytes.len();
        state.queue.push_back(bytes);
        Ok(())
    }

    pub fn waiting(&self) -> usize {
        self.shared.state().queued
    }

    /// What waits is written, and then (finished) the file handed over, `head` first: what goes wrong from here is
    /// logged. A write that failed: the file isn't whole, and is let go.
    pub fn end(self, ending: Ending, head: Vec<u8>) -> io::Result<()> {
        let mut state = self.shared.state();
        let failed = state
            .failed
            .clone()
            .filter(|_| ending == Ending::Finished)
            .map(io::Error::other);
        state.ended = Some(if failed.is_some() { Ending::LetGo } else { ending });
        state.head = head;
        failed.map_or(Ok(()), Err)
    }
}

/// The page's main thread writes what the stream's writer queued, in order, till it ends; whole, the file
/// (`handle`'s) is handed over, its head first.
async fn pump(shared: Arc<Shared>, handle: FileSystemFileHandle, writable: FileSystemWritableFileStream) {
    let state = || shared.state();
    loop {
        let (next, ended) = {
            let mut state = state();
            let next = state.queue.pop_front();
            if let Some(bytes) = &next {
                state.queued -= bytes.len();
            }
            (next, state.ended)
        };
        match (next, ended) {
            (_, Some(Ending::LetGo)) => {
                let _ = writable.abort().await;
                return;
            }
            (Some(bytes), _) => {
                let written = match writable.write_with_js_u8_array(&copied(&bytes)) {
                    Ok(writing) => writing.await.map(drop),
                    Err(why) => Err(why),
                };
                if let Err(why) = written {
                    log::warn!("writing {}: {why:?}", shared.name);
                    state().failed = Some(format!("{why:?}"));
                    let _ = writable.abort().await;
                    return;
                }
            }
            (None, Some(Ending::Finished)) => {
                if let Err(why) = writable.close().await {
                    log::warn!("closing {}: {why:?}", shared.name);
                    return;
                }
                let head = std::mem::take(&mut state().head);
                if let Err(why) = hand_over(&handle, &head, &shared.name).await {
                    log::warn!("handing over {}: {why:?}", shared.name);
                }
                return;
            }
            (None, None) => {
                let _ = sleep(4).await;
            }
        }
    }
}

pub fn open(filter: Filter) -> impl Future<Output = io::Result<Vec<super::File>>> + use<> {
    let picking = pick_files(filter.extensions);
    async move {
        let files = async { picking?.await }.await;
        Ok(chosen(files)?.unwrap_or_default())
    }
}

pub fn open_folder(wanted: Vec<String>) -> impl Future<Output = io::Result<Option<Folder>>> + use<> {
    let picking = pick_folder();
    async move {
        let folder = async {
            let handle = picking?.await?;
            let name = handle.name();
            Ok(Folder {
                name,
                path: None,
                files: wanted_files(Source::Picked(handle), &wanted).await?,
            })
        };
        chosen(folder.await)
    }
}

pub fn download(name: &str, bytes: &[u8]) -> io::Result<()> {
    Blob::new_with_u8_array_sequence(&js_sys::Array::of1(&copied(bytes)))
        .and_then(|blob| hand_over_blob(&blob, name))
        .map_err(error)
}

/// What was dropped: each file, and each folder with its `wanted` files.
async fn read_drop(
    taken: Vec<(Option<web_sys::FileSystemEntry>, Option<web_sys::File>)>,
    wanted: &[String],
) -> Vec<Dropped> {
    let mut out = Vec::new();
    for (entry, file) in taken {
        match (entry, file) {
            (Some(entry), _) if entry.is_directory() => {
                let name = entry.name();
                match wanted_files(Source::Dropped(entry.unchecked_into()), wanted).await {
                    Ok(files) => out.push(Dropped::Folder(Folder {
                        name,
                        path: None,
                        files,
                    })),
                    Err(why) => log::warn!("reading the folder dropped, {name}: {}", error(why)),
                }
            }
            (_, Some(file)) => out.push(Dropped::File(given(file.name(), file))),
            _ => {}
        }
    }
    out
}

pub fn on_drop(wanted: &[&str], dropped: Box<dyn FnMut(Vec<Dropped>)>) {
    let Ok(document) = document() else { return };
    let wanted: Rc<[String]> = wanted.iter().map(|w| w.to_string()).collect();
    let dropped = Rc::new(RefCell::new(dropped));
    let over = Closure::<dyn FnMut(web_sys::Event)>::new(|e: web_sys::Event| e.prevent_default());
    let dropping = Closure::<dyn FnMut(web_sys::DragEvent)>::new(move |e: web_sys::DragEvent| {
        e.prevent_default();
        // (Each item's entry and file taken at once: the drop's data is gone once the handler waits.)
        let mut taken = Vec::new();
        if let Some(items) = e.data_transfer().map(|d| d.items()) {
            for item in (0..items.length())
                .filter_map(|i| items.get(i))
                .filter(|i| i.kind() == "file")
            {
                taken.push((
                    item.webkit_get_as_entry().ok().flatten(),
                    item.get_as_file().ok().flatten(),
                ));
            }
        }
        let (wanted, dropped) = (wanted.clone(), dropped.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let given = read_drop(taken, &wanted).await;
            if !given.is_empty() {
                (dropped.borrow_mut())(given);
            }
        });
    });
    let _ = document.add_event_listener_with_callback("dragover", over.as_ref().unchecked_ref());
    let _ = document.add_event_listener_with_callback("drop", dropping.as_ref().unchecked_ref());
    // (The page's for as long as it is open.)
    over.forget();
    dropping.forget();
}
