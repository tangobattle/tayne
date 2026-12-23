//! A desktop's dialogs (rfd), up beside the window, which goes on.

use super::wanted::wanted_in;
use super::{File, Filter, Folder};
use rfd::AsyncFileDialog;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};

/// (A folder that isn't there stops some systems' dialogs from opening.)
fn starting(dialog: AsyncFileDialog, folder: Option<&Path>) -> AsyncFileDialog {
    match folder.filter(|f| f.is_dir()) {
        Some(folder) => dialog.set_directory(folder),
        None => dialog,
    }
}

pub fn choose_folder(from: Option<&Path>) -> impl Future<Output = Option<PathBuf>> + use<> {
    let chosen = starting(AsyncFileDialog::new(), from).pick_folder();
    async move { chosen.await.map(|f| f.path().to_path_buf()) }
}

fn dialog(filter: Filter) -> AsyncFileDialog {
    let dialog = AsyncFileDialog::new();
    if filter.extensions.is_empty() {
        dialog
    } else {
        dialog.add_filter(filter.kind, filter.extensions)
    }
}

pub fn open(filter: Filter) -> impl Future<Output = io::Result<Vec<File>>> + use<> {
    let chosen = dialog(filter).pick_files();
    async move {
        Ok(chosen
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|f| File::at(f.path().to_path_buf()))
            .collect())
    }
}

pub fn open_folder(wanted: Vec<String>) -> impl Future<Output = io::Result<Option<Folder>>> + use<> {
    let chosen = AsyncFileDialog::new().pick_folder();
    async move { Ok(chosen.await.map(|f| folder(f.path().to_path_buf(), &wanted))) }
}

fn folder(path: PathBuf, wanted: &[String]) -> Folder {
    let files = wanted_in(&path, wanted)
        .into_iter()
        .map(|within| File {
            at: path.join(&within),
            within,
        })
        .collect();
    Folder {
        name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        path: Some(path),
        files,
    }
}

pub fn choose_save(filter: Filter, name: &str, folder: Option<&Path>) -> impl Future<Output = Option<PathBuf>> + use<> {
    let chosen = starting(dialog(filter).set_file_name(name), folder).save_file();
    async move { chosen.await.map(|f| f.path().to_path_buf()) }
}
