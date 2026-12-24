//! For the build script of a crate whose markup draws on tayne's:
//!
//! ```ignore
//! let config = slint_build::CompilerConfiguration::new().with_library_paths(tayne_build::library_paths("ui/tayne"));
//! ```
//!
//! Every crate that compiles markup which reaches tayne's needs this, one that only imports another crate's
//! library too: Slint reads a library's markup again wherever it is used.
//!
//! And for an app's own build script, [`licenses`]: what the app is made of, for its About screen.

pub mod licenses;

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

/// Where Slint finds `@tayne`, the shared markup, `@tayne-battlenetwork`, the pages of a Battle Network build, and
/// `@app`, what the app supplies to them: the folder `app` (from the crate being built), which has `control.slint` and
/// `skin.slint`, and where the app has those pages `battlenetwork.slint`.
pub fn library_paths(app: impl AsRef<Path>) -> HashMap<String, PathBuf> {
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("run by cargo"));
    let app = plain(&here.join(app));
    assert!(app.is_dir(), "no folder {}", app.display());
    HashMap::from([
        ("tayne".to_string(), markup()),
        (
            "tayne-battlenetwork".to_string(),
            root().join("battlenetwork").join("ui"),
        ),
        ("app".to_string(), app),
    ])
}

/// The shared markup's folder.
pub fn markup() -> PathBuf {
    root().join("ui")
}

/// tayne's folder.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("in tayne's folder")
}

/// `path` without its `..`s. (Slint knows a file by its path: one reached by two would be two files, each with its
/// own globals. `canonicalize` would write it a third way on Windows.)
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            part => out.push(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_written_one_way() {
        assert_eq!(plain(Path::new("/a/b/../c/./d")), Path::new("/a/c/d"));
        assert!(markup().join("nav.slint").is_file());
    }
}
