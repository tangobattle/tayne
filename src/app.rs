//! What an app supplies: its controls, what each belongs to, and the globals Slint made for it.

use crate::nav::{Key, Rect, Registry};
use std::cell::RefCell;
use std::fmt::Debug;
use std::hash::Hash;
use std::rc::Rc;

/// An app the focus is kept in. [`app!`](crate::app!) makes one of the app's generated markup.
pub trait App: Sized + 'static {
    /// Its controls: the `Control` enum of its `@app/control.slint`.
    type Control: Copy + Eq + Ord + Hash + Debug + 'static;
    /// What a control is part of: a screen, or what opens over one and holds the keys while it is open.
    type Part: Copy + Eq + Debug;
    /// What the focus is remembered by: a screen, or a part of one that replaces the rest.
    type View: Eq + Hash;
    /// Its window.
    type Ui;

    fn part(id: Self::Control) -> Option<Self::Part>;
    /// The scrolling page a control is on, if it is on one.
    fn page(id: Self::Control) -> Option<Self::Control>;

    /// The UI's controls are registered in `registry` from now on.
    fn connect(ui: &Self::Ui, registry: Rc<RefCell<Registry<Self>>>);
    /// Where the focus and the cursor are.
    fn tell(ui: &Self::Ui, focus: Focus<Self::Control>);
    /// Enter was pressed, the `seq`th time.
    fn press(ui: &Self::Ui, seq: i32);
    /// Page or list `id` is to scroll by `dy`, sliding or at once: the `seq`th scroll asked for.
    fn scroll(ui: &Self::Ui, id: Self::Control, dy: f32, slides: bool, seq: i32);
    /// Field `key` is to be edited from `seed`, or its own text where that is empty: the `seq`th edit.
    fn edit(ui: &Self::Ui, key: Key<Self::Control>, seed: &str, seq: i32);
}

/// What the UI is told as the focus settles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focus<C> {
    pub key: Option<Key<C>>,
    /// Where the cursor is, on its way to the focused control or there.
    pub cursor: Option<Rect>,
    pub shown: bool,
    pub pad: bool,
    pub editing: bool,
    pub grabbed: bool,
}

/// Makes `$name` the [`App`] of a window `$window`, whose markup Slint compiled into the module `$ui` (with the
/// globals and enums of `@tayne/nav.slint`).
#[macro_export]
macro_rules! app {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            ui: $ui:ident,
            window: $window:ty,
            view: $view:ty,
            part: $part:ty = $part_of:expr,
            page: $page_of:expr $(,)?
        }
    ) => {
        $(#[$meta])*
        $vis struct $name;

        impl $crate::App for $name {
            type Control = $ui::Control;
            type Part = $part;
            type View = $view;
            type Ui = $window;

            fn part(id: $ui::Control) -> Option<$part> {
                $part_of(id)
            }

            fn page(id: $ui::Control) -> Option<$ui::Control> {
                $page_of(id)
            }

            fn connect(ui: &$window, registry: ::std::rc::Rc<::std::cell::RefCell<$crate::Registry<Self>>>) {
                use $crate::{Kind, Rect, Registry};
                let nav = $crate::slint::ComponentHandle::global::<$ui::Nav>(ui);
                let r = registry.clone();
                nav.on_register(move |id, index, kind| {
                    let kind = match kind {
                        $ui::NavKind::Button => Kind::Button,
                        $ui::NavKind::Stepper => Kind::Stepper,
                        $ui::NavKind::Field => Kind::Field,
                        $ui::NavKind::Page => Kind::Page,
                        $ui::NavKind::List => Kind::List,
                    };
                    Registry::register(&r, id, index, kind)
                });
                let r = registry.clone();
                nav.on_place(move |id, index, x, y, w, h, enabled| {
                    Registry::place(&r, id, index, Rect { x, y, w, h }, enabled)
                });
                let r = registry.clone();
                nav.on_page(move |id, x, y, w, h, content, scroll| {
                    Registry::page(&r, id, Rect { x, y, w, h }, content, scroll)
                });
                let r = registry.clone();
                nav.on_list(move |id, rows, pitch, row_height, scroll, row_width| {
                    Registry::list(&r, id, rows, pitch, row_height, scroll, row_width)
                });
                nav.on_grid(move |id, columns, starts, heading, width, across| {
                    let starts = $crate::slint::Model::iter(&starts).collect();
                    Registry::grid(&registry, id, columns, starts, heading, width, across)
                });
            }

            fn tell(ui: &$window, focus: $crate::Focus<$ui::Control>) {
                let nav = $crate::slint::ComponentHandle::global::<$ui::Nav>(ui);
                nav.set_id(focus.key.map(|k| k.id).unwrap_or_default());
                nav.set_index(focus.key.map_or(0, |k| k.index));
                if let Some(at) = focus.cursor {
                    nav.set_x(at.x);
                    nav.set_y(at.y);
                    nav.set_w(at.w);
                    nav.set_h(at.h);
                }
                nav.set_shown(focus.shown);
                nav.set_pad(focus.pad);
                nav.set_editing(focus.editing);
                nav.set_grabbed(focus.grabbed);
            }

            fn press(ui: &$window, seq: i32) {
                $crate::slint::ComponentHandle::global::<$ui::Nav>(ui).set_press_seq(seq);
            }

            fn scroll(ui: &$window, id: $ui::Control, dy: f32, slides: bool, seq: i32) {
                let nav = $crate::slint::ComponentHandle::global::<$ui::Nav>(ui);
                nav.set_reveal_id(id);
                nav.set_reveal_dy(dy);
                nav.set_reveal_slides(slides);
                nav.set_reveal_seq(seq);
            }

            fn edit(ui: &$window, key: $crate::Key<$ui::Control>, seed: &str, seq: i32) {
                let nav = $crate::slint::ComponentHandle::global::<$ui::Nav>(ui);
                nav.set_id(key.id);
                nav.set_index(key.index);
                nav.set_edit_seed(seed.into());
                nav.set_editing(true);
                nav.set_edit_seq(seq);
            }
        }
    };
}
