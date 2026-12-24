//! The software an app is made of, for its About screen: every package built into it for the target being built, each
//! with its name, version, license, repository and the license files it ships, and the fonts it bundles with theirs.
//!
//! ```ignore
//! // build.rs
//! tayne_build::licenses::write("app", &[Font { name: "Chakra Petch", license: "OFL-1.1", files: &["fonts/OFL.txt"] }]);
//!
//! // The app
//! mod licenses {
//!     include!(concat!(env!("OUT_DIR"), "/licenses.rs"));
//! }
//! ```
//!
//! What is written has `Software`, the lists `FONTS` and `PACKAGES` of it, and `TEXTS`, the license files' texts, once
//! each (many packages ship the same).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// A font the app bundles.
pub struct Font<'a> {
    pub name: &'a str,
    /// Its license, as an SPDX expression.
    pub license: &'a str,
    /// Its license files, from the folder of the crate being built.
    pub files: &'a [&'a str],
}

const TYPES: &str = "\
/// A font or a package: its name, its version (a font's: none), its license as it states it (an SPDX expression), its
/// repository, and its license files, each a name and its text (in `TEXTS`).
pub struct Software {
    pub name: &'static str,
    pub version: &'static str,
    pub license: &'static str,
    pub repository: &'static str,
    pub texts: &'static [(&'static str, usize)],
}

";

struct Package {
    name: String,
    version: String,
    license: String,
    repository: String,
    texts: Vec<(String, usize)>,
}

/// The license files' texts, once each.
#[derive(Default)]
struct Texts(Vec<String>);

impl Texts {
    fn place(&mut self, text: &str) -> usize {
        let text = text.replace("\r\n", "\n").trim().to_string();
        self.0.iter().position(|t| *t == text).unwrap_or_else(|| {
            self.0.push(text);
            self.0.len() - 1
        })
    }
}

/// Write `licenses.rs` in `OUT_DIR`, for the app that is the package `app` of the workspace being built: `fonts`, and
/// the packages `cargo tree` lists for it with its default features (not the tools that build or test it), and the
/// sources of a library a build script compiles into it (a `*-src` package). The workspace's own crates are the app's,
/// and are none of it.
pub fn write(app: &str, fonts: &[Font]) {
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("run by cargo"));
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("run by cargo"));
    let target = std::env::var("TARGET").expect("run by cargo");
    let cargo = std::env::var_os("CARGO").expect("run by cargo");
    let manifest = here.join("Cargo.toml");

    // (`--locked`: the build's own Cargo.lock is not this script's to change.)
    let run = |args: &[&str]| -> Vec<u8> {
        let output = std::process::Command::new(&cargo)
            .args(args)
            .args(["--locked", "--manifest-path"])
            .arg(&manifest)
            .output()
            .expect("cargo runs");
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "cargo {} failed: {said}", args[0]);
        output.stdout
    };
    // (Each package as `cargo tree` prints it: "name vVersion", then where it is from unless the registry.)
    let tree = |edges: &str| -> BTreeSet<(String, String)> {
        let out = run(&[
            "tree", "-p", app, "-e", edges, "--target", &target, "--prefix", "none", "-f", "{p}",
        ]);
        String::from_utf8_lossy(&out)
            .lines()
            .filter_map(|line| {
                let mut words = line.split(' ');
                Some((words.next()?.to_string(), words.next()?.strip_prefix('v')?.to_string()))
            })
            .collect()
    };
    let mut built = tree("normal");
    built.extend(
        tree("normal,build")
            .into_iter()
            .filter(|(name, _)| name.ends_with("-src")),
    );

    let metadata = run(&["metadata", "--format-version", "1", "--filter-platform", &target]);
    let metadata: serde_json::Value = serde_json::from_slice(&metadata).expect("cargo metadata's JSON");
    let word = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_string();
    let list = |value: &serde_json::Value| value.as_array().cloned().unwrap_or_default();
    let members: BTreeSet<String> = list(&metadata["workspace_members"]).iter().map(word).collect();

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", manifest.display());
    let lock = Path::new(&word(&metadata["workspace_root"])).join("Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock.display());

    let mut texts = Texts::default();
    let mut packages: Vec<Package> = list(&metadata["packages"])
        .iter()
        .filter(|p| !members.contains(&word(&p["id"])) && built.contains(&(word(&p["name"]), word(&p["version"]))))
        .map(|p| {
            let dir = PathBuf::from(word(&p["manifest_path"]));
            let dir = dir.parent().expect("a manifest is in a folder");
            let mut files = license_files(dir);
            if let Some(file) = p["license_file"].as_str().map(|file| dir.join(file))
                && !files.contains(&file)
            {
                files.push(file);
            }
            // (One of a repository's crates: its license may be the repository's.)
            if files.is_empty() && word(&p["source"]).starts_with("git+") {
                files = repository_licenses(dir);
            }
            let read = |file: &PathBuf| {
                let text = std::fs::read(file).ok()?;
                let name = file.strip_prefix(dir).ok().or(file.file_name().map(Path::new))?;
                let name = name.to_string_lossy().replace('\\', "/");
                Some((name, texts.place(&String::from_utf8_lossy(&text))))
            };
            Package {
                name: word(&p["name"]),
                version: word(&p["version"]),
                license: word(&p["license"]),
                repository: word(&p["repository"]),
                texts: files.iter().filter_map(read).collect(),
            }
        })
        .collect();
    packages.sort_by_key(|p| (p.name.to_ascii_lowercase(), p.version.clone()));

    let fonts: Vec<Package> = fonts
        .iter()
        .map(|font| Package {
            name: font.name.to_string(),
            version: String::new(),
            license: font.license.to_string(),
            repository: String::new(),
            texts: font
                .files
                .iter()
                .map(|file| {
                    let path = here.join(file);
                    println!("cargo:rerun-if-changed={}", path.display());
                    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                    let name = path.file_name().expect("a file").to_string_lossy().into_owned();
                    (name, texts.place(&text))
                })
                .collect(),
        })
        .collect();

    let mut rs = String::from(TYPES);
    for (name, list) in [("FONTS", &fonts), ("PACKAGES", &packages)] {
        writeln!(rs, "pub static {name}: &[Software] = &[").unwrap();
        for p in list {
            writeln!(
                rs,
                "    Software {{ name: {:?}, version: {:?}, license: {:?}, repository: {:?}, texts: &{:?} }},",
                p.name, p.version, p.license, p.repository, p.texts
            )
            .unwrap();
        }
        writeln!(rs, "];\n").unwrap();
    }
    writeln!(rs, "pub static TEXTS: &[&str] = &{:?};", texts.0).unwrap();
    std::fs::write(out.join("licenses.rs"), rs).expect("OUT_DIR is writable");
}

fn is_license_file(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    ["LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"]
        .iter()
        .any(|start| name.starts_with(start))
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// What is in a folder, in order; nothing, if it can't be read.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

/// A package's license files: by name, in its folder, in a `LICENSES` folder, or in a folder of its own (a library it
/// builds from source keeps its license there: Luau's, mGBA's).
fn license_files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for path in entries(dir) {
        if path.is_dir() {
            let all = name_of(&path).eq_ignore_ascii_case("LICENSES");
            let inner = entries(&path).into_iter().filter(|p| p.is_file());
            found.extend(inner.filter(|p| all || is_license_file(&name_of(p))));
        } else if is_license_file(&name_of(&path)) {
            found.push(path);
        }
    }
    found
}

/// The license files at the root of the repository `dir` is in, as cargo checked it out.
fn repository_licenses(dir: &Path) -> Vec<PathBuf> {
    let root = dir
        .ancestors()
        .find(|dir| dir.join(".git").exists() || dir.join(".cargo-ok").exists());
    let files = root
        .map(entries)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.is_file());
    files.filter(|p| is_license_file(&name_of(p))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_kept_once() {
        let mut texts = Texts::default();
        assert_eq!(texts.place("MIT\r\nas is\r\n"), 0);
        assert_eq!(texts.place("Zlib"), 1);
        assert_eq!(texts.place("MIT\nas is"), 0);
    }

    #[test]
    fn license_files_are_known_by_name() {
        assert!(
            ["LICENSE", "license-mit.txt", "COPYING.LESSER"]
                .into_iter()
                .all(is_license_file)
        );
        assert!(!["README.md", "src"].into_iter().any(is_license_file));
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(
            repository_licenses(here).iter().map(|p| name_of(p)).collect::<Vec<_>>(),
            ["LICENSE"]
        );
    }
}
