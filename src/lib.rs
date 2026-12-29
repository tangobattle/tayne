//! The UI layer Tango and Nettai share.
//!
//! The Rust here keeps the focus ([`Nav`]); the markup in `ui/` (imported as `@tayne/…`, by way of `tayne-build`)
//! has the controls that tell it where they are, and the widgets made of them. An app supplies what differs, in a
//! folder of its own that the markup imports as `@app`: `control.slint`, with the enum of its controls (`Control`,
//! whose first is `none`), and `skin.slint`, with how it looks (`Skin`). [`app!`] ties the two halves together.
//!
//! With the feature `files`: the player's files, chosen and saved (`files`), and the clipboard (`clipboard`).
//!
//! With the feature `device`: what an app asks of the device it runs on (`device`).
//!
//! With the feature `input`: which keys and gamepad inputs press an app's buttons, and what is held (`input`),
//! and a page to change them on (`controls`).

mod app;
#[cfg(feature = "files")]
pub mod clipboard;
#[cfg(feature = "input")]
pub mod controls;
#[cfg(feature = "device")]
pub mod device;
#[cfg(feature = "files")]
pub mod files;
mod held;
#[cfg(feature = "input")]
pub mod input;
#[cfg(all(android, any(feature = "device", feature = "files")))]
mod java;
mod nav;
mod scroll;

pub use app::{App, Focus};
pub use held::Held;
pub use nav::{
    Did, Direction, Grid, GridCell, GridLine, Key, Kind, Nav, Rect, Registry, in_zones, neighbor, reading_order,
};
pub use scroll::Scroll;
#[doc(hidden)]
pub use slint;
