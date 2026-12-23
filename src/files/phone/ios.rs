//! iOS's pickers, share sheet and pasteboard (UIKit), on the main thread, which is the window's.
//!
//! The pickers are `UIDocumentPickerViewController`s, presented over the app's top view controller: files are picked
//! as copies (the system puts them in the app's container), which are moved into their lot; a folder is picked as it
//! is, its access held (it is security-scoped) while its wanted files are copied out on a thread of their own.

use super::{Lot, answer, lot};
use crate::files::wanted::wanted_in;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
#[cfg(feature = "pictures")]
use objc2_foundation::NSData;
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::{
    UIActivityViewController, UIApplication, UIDocumentPickerDelegate, UIDocumentPickerViewController, UIPasteboard,
    UIViewController, UIWindowScene,
};
use objc2_uniform_type_identifiers::UTType;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

/// What a picker asked for: its request, and for a folder the paths wanted in it.
struct Asked {
    request: u64,
    folder: Option<Vec<String>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TaynePicked"]
    #[ivars = Asked]
    struct Picked;

    unsafe impl NSObjectProtocol for Picked {}

    unsafe impl UIDocumentPickerDelegate for Picked {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn did_pick(&self, _picker: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            picked(self.ivars(), urls);
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn was_cancelled(&self, _picker: &UIDocumentPickerViewController) {
            answer(self.ivars().request, Ok(None));
        }
    }
);

impl Picked {
    fn new(main: MainThreadMarker, asked: Asked) -> Retained<Picked> {
        let this = Picked::alloc(main).set_ivars(asked);
        // SAFETY: NSObject's `init`, on a class of NSObject's.
        unsafe { msg_send![super(this), init] }
    }
}

thread_local! {
    /// The pickers' delegates while they are up (a picker holds its delegate weakly), by request.
    static DELEGATES: RefCell<HashMap<u64, Retained<Picked>>> = RefCell::new(HashMap::new());
    /// The folders whose access is held while their files are copied, by request.
    static HELD: RefCell<HashMap<u64, Retained<NSURL>>> = RefCell::new(HashMap::new());
}

/// The answer to `request` is heard, or no longer waited for: its delegate and its folder's access let go.
pub fn closed(request: u64) {
    DELEGATES.with(|d| d.borrow_mut().remove(&request));
    if let Some(folder) = HELD.with(|h| h.borrow_mut().remove(&request)) {
        // SAFETY: access to this URL was started when it was picked, and is stopped once.
        unsafe { folder.stopAccessingSecurityScopedResource() };
    }
}

pub fn temporary() -> Result<PathBuf, String> {
    Ok(std::env::temp_dir())
}

fn main_thread() -> Result<MainThreadMarker, String> {
    MainThreadMarker::new().ok_or_else(|| "not on the main thread".into())
}

pub fn open(request: u64, extensions: &[&str]) -> Result<(), String> {
    let main = main_thread()?;
    let mut types: Vec<Retained<UTType>> = extensions
        .iter()
        .filter_map(|e| UTType::typeWithFilenameExtension(&NSString::from_str(e)))
        .collect();
    if types.is_empty() {
        // SAFETY: the framework's constant.
        types.push(unsafe { objc2_uniform_type_identifiers::UTTypeData }.retain());
    }
    let picker = UIDocumentPickerViewController::initForOpeningContentTypes_asCopy(
        UIDocumentPickerViewController::alloc(main),
        &NSArray::from_retained_slice(&types),
        true,
    );
    picker.setAllowsMultipleSelection(true);
    present(main, &picker, Asked { request, folder: None })
}

pub fn open_folder(request: u64, wanted: Vec<String>) -> Result<(), String> {
    let main = main_thread()?;
    // SAFETY: the framework's constant.
    let folder = unsafe { objc2_uniform_type_identifiers::UTTypeFolder };
    let picker = UIDocumentPickerViewController::initForOpeningContentTypes(
        UIDocumentPickerViewController::alloc(main),
        &NSArray::from_slice(&[folder]),
    );
    present(
        main,
        &picker,
        Asked {
            request,
            folder: Some(wanted),
        },
    )
}

/// The picker over the app's top view controller, `asked` its delegate.
fn present(main: MainThreadMarker, picker: &UIDocumentPickerViewController, asked: Asked) -> Result<(), String> {
    let request = asked.request;
    let top = top(main).ok_or("there is nothing to open the picker over")?;
    let delegate = Picked::new(main, asked);
    picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    DELEGATES.with(|d| d.borrow_mut().insert(request, delegate));
    top.presentViewController_animated_completion(picker, true, None);
    Ok(())
}

/// What was picked, copied in: files (copies already) moved into their lot, a folder's wanted files copied out of it.
fn picked(asked: &Asked, urls: &NSArray<NSURL>) {
    let request = asked.request;
    let paths: Vec<PathBuf> = urls
        .iter()
        .filter_map(|u| u.path())
        .map(|p| PathBuf::from(p.to_string()))
        .collect();
    let Some(wanted) = &asked.folder else {
        return answer(request, moved(request, paths).map(Some).map_err(|e| e.to_string()));
    };
    let (Some(url), Some(root)) = (urls.firstObject(), paths.into_iter().next()) else {
        return answer(request, Ok(None));
    };
    // SAFETY: the URL the picker gave; its access is stopped once (`closed`).
    if unsafe { url.startAccessingSecurityScopedResource() } {
        HELD.with(|h| h.borrow_mut().insert(request, url));
    }
    let wanted = wanted.clone();
    let copying = std::thread::Builder::new().name("tayne-picked".into()).spawn(move || {
        answer(
            request,
            copied(request, &root, &wanted).map(Some).map_err(|e| e.to_string()),
        );
    });
    if let Err(why) = copying {
        answer(request, Err(why.to_string()));
    }
}

fn moved(request: u64, paths: Vec<PathBuf>) -> io::Result<Lot> {
    let dir = lot(request)?;
    let mut files = Vec::new();
    for (at, from) in paths.into_iter().enumerate() {
        let within = format!("{at}/{}", from.file_name().unwrap_or_default().to_string_lossy());
        std::fs::create_dir_all(dir.join(at.to_string()))?;
        std::fs::rename(&from, dir.join(&within))?;
        files.push(within);
    }
    Ok(Lot {
        dir,
        name: String::new(),
        files,
    })
}

fn copied(request: u64, root: &Path, wanted: &[String]) -> io::Result<Lot> {
    let dir = lot(request)?;
    let files = wanted_in(root, wanted);
    for file in &files {
        let to = dir.join(file);
        std::fs::create_dir_all(to.parent().unwrap_or(&dir))?;
        std::fs::copy(root.join(file), &to)?;
    }
    Ok(Lot {
        dir,
        name: root.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        files,
    })
}

/// (Asked for from any thread, and opened on the window's.)
pub fn hand_over(path: PathBuf) {
    let shared = path.clone();
    if let Err(why) = slint::invoke_from_event_loop(move || share(&shared)) {
        log::warn!("handing over {}: {why}", path.display());
    }
}

/// The file at `path` to the share sheet, over the app's top view controller (on an iPad a popover from the
/// screen's foot).
fn share(path: &Path) {
    let Some(main) = MainThreadMarker::new() else {
        return log::warn!("handing over {}: not on the main thread", path.display());
    };
    let Some(top) = top(main) else {
        return log::warn!("handing over {}: no view controller to present over", path.display());
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let item: &AnyObject = &url;
    // SAFETY: the items are objects the share sheet takes (a file URL).
    let sheet = unsafe {
        UIActivityViewController::initWithActivityItems_applicationActivities(
            UIActivityViewController::alloc(main),
            &NSArray::from_slice(&[item]),
            None,
        )
    };
    if let (Some(popover), Some(view)) = (sheet.popoverPresentationController(), top.view()) {
        let bounds = view.bounds();
        popover.setSourceView(Some(&view));
        popover.setSourceRect(CGRect::new(
            CGPoint::new(bounds.size.width / 2.0, bounds.size.height - 1.0),
            CGSize::new(1.0, 1.0),
        ));
    }
    top.presentViewController_animated_completion(&sheet, true, None);
}

pub fn copy_text(text: &str) -> Result<(), String> {
    // SAFETY: a string, as the pasteboard takes.
    unsafe { UIPasteboard::generalPasteboard().setString(Some(&NSString::from_str(text))) };
    Ok(())
}

#[cfg(feature = "pictures")]
pub fn copy_png(png: &[u8]) -> Result<(), String> {
    // SAFETY: the framework's constant, and data of the type it names.
    unsafe {
        let kind = objc2_uniform_type_identifiers::UTTypePNG.identifier();
        UIPasteboard::generalPasteboard().setData_forPasteboardType(&NSData::with_bytes(png), &kind);
    }
    Ok(())
}

/// The view controller on top: the app's window's root, or what it presents (a picker presented over another's).
fn top(main: MainThreadMarker) -> Option<Retained<UIViewController>> {
    let scenes = UIApplication::sharedApplication(main).connectedScenes().allObjects();
    let window = scenes
        .iter()
        .filter_map(|s| s.downcast::<UIWindowScene>().ok())
        .find_map(|s| s.keyWindow().or_else(|| s.windows().firstObject()))?;
    let mut top = window.rootViewController()?;
    while let Some(over) = top.presentedViewController() {
        top = over;
    }
    Some(top)
}
