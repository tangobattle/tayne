//! Focus and navigation.
//!
//! There is one focus, and it is here. Every focusable control tells this module where it is in the window (the
//! [`Registry`], which the markup's `Focusable`, `ScrollPage` and `ListView` fill), so the neighbor in a direction
//! is found from the rectangles: no screen writes key handling of its own, and a control added to a screen is
//! reachable by being there. Tab goes through the same rectangles in reading order. A screen's last focus is
//! remembered ([`Nav::enter`]); while a dialog or a menu is open over a screen, the keys reach nothing but the
//! controls of its part ([`Nav::open`]).
//!
//! What a key does to the focused control is decided here too ([`Nav::confirm`], [`Nav::go`]): the control's kind
//! says whether Left and Right change it or move on, and whether Enter activates it, takes it (a setting, which
//! Left and Right then change: [`Nav::grabbed`]) or starts an edit. The app is told what happened ([`Did`]).

use crate::app::{App, Focus};
use crate::scroll::Scroll;
use slint::{Model, ModelRc, ModelTracker};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

/// A rectangle in the window, in the UI's units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// This rectangle (in the window) as `room` sees it: from its corner.
    pub fn within(&self, room: &Rect) -> Rect {
        Rect {
            x: self.x - room.x,
            y: self.y - room.y,
            ..*self
        }
    }

    fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// A control, and its index (a row's place in its list, else 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key<C> {
    pub id: C,
    pub index: i32,
}

impl<C> Key<C> {
    pub fn new(id: C, index: i32) -> Key<C> {
        Key { id, index }
    }

    /// Its row: its index, which is never less than the first.
    pub fn row(self) -> usize {
        self.index.max(0) as usize
    }
}

/// Whether the keys reach `id` while `scope` is open over the screen.
fn within<A: App>(id: A::Control, scope: Option<A::Part>) -> bool {
    scope.is_none_or(|part| A::part(id) == Some(part))
}

/// What a control does with the keys (the markup's `NavKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Button,
    /// A setting: Enter takes it, and Left and Right change it while it is taken.
    Stepper,
    Field,
    /// Not controls: a scrolling page, and a list, whose rows the focus goes through.
    Page,
    List,
}

/// How near a control a point is taken to be over it ([`Registry::over`]).
const NEAR: f32 = 16.0;

struct Item {
    rect: Rect,
    kind: Kind,
    enabled: bool,
    /// How many of it exist (a row made again exists twice for a moment).
    alive: u32,
}

/// A scrolling page: where its view is, how tall what it holds is, and how far it is scrolled. The controls whose
/// names begin with its name are in it.
#[derive(Default)]
struct Page {
    view: Rect,
    content: f32,
    scroll: f32,
    alive: u32,
}

/// A list of rows: its view and how tall its rows are together (never less than the view), and its rows' count,
/// pitch, height, width, and how far it is scrolled.
#[derive(Default)]
struct List {
    view: Rect,
    content: f32,
    rows: i32,
    pitch: f32,
    row_height: f32,
    row_width: f32,
    scroll: f32,
    alive: u32,
    /// Its rows are cells, several to a line ([`Grid`]): `pitch` is then its lines', `row_height` a cell's.
    grid: Option<Grid>,
}

impl List {
    /// Where row `i` is, from the top left of what the list holds.
    fn place(&self, i: i32) -> Rect {
        let (x, y, w) = match &self.grid {
            Some(g) => {
                let at = g.cell(i);
                (
                    at.column as f32 * g.across,
                    at.line as f32 * self.pitch + (at.group + 1) as f32 * g.heading,
                    g.width,
                )
            }
            None => (0.0, i as f32 * self.pitch, self.row_width),
        };
        Rect {
            x,
            y,
            w,
            h: self.row_height,
        }
    }

    /// Where row `i` is in the window, as the list is scrolled, whether or not it is in view.
    fn row(&self, i: i32) -> Rect {
        let at = self.place(i);
        Rect {
            x: self.view.x + at.x,
            y: self.view.y + at.y - self.scroll,
            ..at
        }
    }

    /// What is scrolled into view for row `i`: the row, with its group's heading where it is in the group's first line.
    fn shown_for(&self, i: i32) -> Rect {
        let row = self.row(i);
        match &self.grid {
            Some(g) if g.first_line(i) => Rect {
                y: row.y - g.heading,
                h: row.h + g.heading,
                ..row
            },
            _ => row,
        }
    }

    /// The row an arrow goes to from row `i`, if there is one in the list that way.
    fn step(&self, i: i32, dir: Direction) -> Option<i32> {
        let to = match (&self.grid, dir) {
            (Some(g), _) => return g.step(i, dir, self.rows),
            (None, Direction::Up) => i - 1,
            (None, Direction::Down) => i + 1,
            _ => return None,
        };
        (0..self.rows).contains(&to).then_some(to)
    }
}

/// How a list's cells are laid out (the markup's `GridView`): in groups, each under a heading, `columns` to a line, each
/// group beginning a line of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    columns: i32,
    /// Each group's first cell, in order, the first of them 0.
    starts: Vec<i32>,
    /// How tall a heading is, how wide a cell, and how far apart the columns.
    heading: f32,
    width: f32,
    across: f32,
}

/// Where a cell is in a [`Grid`]: its line, counting every group's, its column and its group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridCell {
    pub line: i32,
    pub column: i32,
    pub group: i32,
}

/// A line of a [`Grid`]'s cells: the first of them, how many, its group, and whether it is the group's first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridLine {
    pub first: i32,
    pub count: i32,
    pub group: i32,
    pub begins: bool,
}

impl Grid {
    pub fn new(columns: i32, starts: Vec<i32>) -> Grid {
        Grid {
            columns: columns.max(1),
            starts,
            ..Grid::default()
        }
    }

    /// The group of cell `i`.
    fn group(&self, i: i32) -> usize {
        self.starts.partition_point(|&s| s <= i).saturating_sub(1)
    }

    fn start(&self, group: usize) -> i32 {
        self.starts.get(group).copied().unwrap_or(0)
    }

    pub fn cell(&self, i: i32) -> GridCell {
        let group = self.group(i);
        let before: i32 = (0..group)
            .map(|g| self.lines_of(self.start(g + 1) - self.start(g)))
            .sum();
        let within = i - self.start(group);
        GridCell {
            line: before + within / self.columns,
            column: within % self.columns,
            group: group as i32,
        }
    }

    fn lines_of(&self, cells: i32) -> i32 {
        (cells.max(0) + self.columns - 1) / self.columns
    }

    /// Whether cell `i` is in its group's first line.
    fn first_line(&self, i: i32) -> bool {
        i - self.start(self.group(i)) < self.columns
    }

    /// The lines of `count` cells, in order.
    pub fn lines(&self, count: i32) -> Vec<GridLine> {
        let mut lines = Vec::new();
        for (group, &start) in self.starts.iter().enumerate() {
            let end = self.starts.get(group + 1).copied().unwrap_or(count).min(count);
            let mut first = start;
            while first < end {
                lines.push(GridLine {
                    first,
                    count: (end - first).min(self.columns),
                    group: group as i32,
                    begins: first == start,
                });
                first += self.columns;
            }
        }
        lines
    }

    /// The cell an arrow goes to from cell `i` of `count`: beside it in its line, or in the line over or under it the one
    /// in its column (the last, where that line is shorter).
    fn step(&self, i: i32, dir: Direction, count: i32) -> Option<i32> {
        let lines = self.lines(count);
        let at = self.cell(i);
        let line = lines.get(at.line as usize)?;
        let other = |to: i32| {
            let to = lines.get(usize::try_from(to).ok()?)?;
            Some(to.first + at.column.min(to.count - 1))
        };
        match dir {
            Direction::Left => (at.column > 0).then(|| i - 1),
            Direction::Right => (at.column + 1 < line.count).then(|| i + 1),
            Direction::Up => other(at.line - 1),
            Direction::Down => other(at.line + 1),
        }
    }
}

/// Where every focusable thing on screen is. The markup fills it ([`App::connect`]); a control leaves it when it
/// is destroyed ([`Token`]).
pub struct Registry<A: App> {
    items: HashMap<Key<A::Control>, Item>,
    pages: HashMap<A::Control, Page>,
    lists: HashMap<A::Control, List>,
    /// Called whenever something came, went or moved.
    wake: Option<Rc<dyn Fn()>>,
}

impl<A: App> Default for Registry<A> {
    fn default() -> Self {
        Registry {
            items: HashMap::new(),
            pages: HashMap::new(),
            lists: HashMap::new(),
            wake: None,
        }
    }
}

/// What a registered thing holds while it exists: a model of no rows, which the UI keeps in a property and
/// drops with the control. Dropping it takes the control out of the registry (Slint tells nothing when an
/// element is destroyed; a property's value being dropped is the one sign there is).
struct Token<A: App> {
    registry: Weak<RefCell<Registry<A>>>,
    key: Key<A::Control>,
    kind: Kind,
}

impl<A: App> Model for Token<A> {
    type Data = i32;

    fn row_count(&self) -> usize {
        0
    }

    fn row_data(&self, _: usize) -> Option<i32> {
        None
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &()
    }
}

impl<A: App> Drop for Token<A> {
    fn drop(&mut self) {
        fn gone<K: std::hash::Hash + Eq, V>(map: &mut HashMap<K, V>, key: &K, alive: impl Fn(&mut V) -> &mut u32) {
            if let Some(v) = map.get_mut(key) {
                *alive(v) -= 1;
                if *alive(v) == 0 {
                    map.remove(key);
                }
            }
        }
        let Some(registry) = self.registry.upgrade() else {
            return;
        };
        {
            // (A control is never destroyed inside one of the registry's own calls.)
            let Ok(mut r) = registry.try_borrow_mut() else { return };
            match self.kind {
                Kind::Page => gone(&mut r.pages, &self.key.id, |p| &mut p.alive),
                Kind::List => gone(&mut r.lists, &self.key.id, |l| &mut l.alive),
                _ => gone(&mut r.items, &self.key, |i| &mut i.alive),
            }
        }
        Registry::changed(&registry);
    }
}

impl<A: App> Registry<A> {
    /// A control (or a page, or a list) exists: the token to keep while it does.
    pub fn register(registry: &Rc<RefCell<Self>>, id: A::Control, index: i32, kind: Kind) -> ModelRc<i32> {
        let key = Key::new(id, index);
        {
            let mut r = registry.borrow_mut();
            match kind {
                Kind::Page => r.pages.entry(id).or_default().alive += 1,
                Kind::List => r.lists.entry(id).or_default().alive += 1,
                _ => {
                    let item = r.items.entry(key).or_insert(Item {
                        rect: Rect::default(),
                        kind,
                        enabled: true,
                        alive: 0,
                    });
                    item.alive += 1;
                    item.kind = kind;
                }
            }
        }
        Registry::changed(registry);
        ModelRc::new(Token {
            registry: Rc::downgrade(registry),
            key,
            kind,
        })
    }

    fn changed(registry: &Rc<RefCell<Self>>) {
        let wake = registry.borrow().wake.clone();
        if let Some(wake) = wake {
            wake();
        }
    }

    /// Where a control is, and whether the focus can go to it.
    pub fn place(registry: &Rc<RefCell<Self>>, id: A::Control, index: i32, rect: Rect, enabled: bool) {
        if let Some(item) = registry.borrow_mut().items.get_mut(&Key::new(id, index)) {
            item.rect = rect;
            item.enabled = enabled;
        }
        Registry::changed(registry);
    }

    /// Where a page's (or a list's) view is, how tall what it holds is, and how far it is scrolled.
    pub fn page(registry: &Rc<RefCell<Self>>, id: A::Control, view: Rect, content: f32, scroll: f32) {
        {
            let mut r = registry.borrow_mut();
            if let Some(p) = r.pages.get_mut(&id) {
                (p.view, p.content, p.scroll) = (view, content, scroll);
            }
            if let Some(l) = r.lists.get_mut(&id) {
                (l.view, l.content, l.scroll) = (view, content, scroll);
            }
        }
        Registry::changed(registry);
    }

    /// A list's rows: how many, how far apart, how tall and wide, and how far they are scrolled.
    pub fn list(
        registry: &Rc<RefCell<Self>>,
        id: A::Control,
        rows: i32,
        pitch: f32,
        row_height: f32,
        scroll: f32,
        row_width: f32,
    ) {
        if let Some(l) = registry.borrow_mut().lists.get_mut(&id) {
            (l.rows, l.pitch, l.row_height, l.scroll, l.row_width) = (rows, pitch, row_height, scroll, row_width);
        }
        Registry::changed(registry);
    }

    /// List `id`'s rows are cells ([`Grid`]): how many to a line, each group's first, how tall the groups' headings are,
    /// how wide a cell is and how far apart the columns.
    pub fn grid(
        registry: &Rc<RefCell<Self>>,
        id: A::Control,
        columns: i32,
        starts: Vec<i32>,
        heading: f32,
        width: f32,
        across: f32,
    ) {
        registry.borrow_mut().lists.entry(id).or_default().grid = Some(Grid {
            heading,
            width,
            across,
            ..Grid::new(columns, starts)
        });
        Registry::changed(registry);
    }

    /// A page's or a list's view, how far it is scrolled, and how far it can be, where it is laid out and can
    /// scroll.
    fn scrolling(&self, id: A::Control) -> Option<(Rect, f32, f32)> {
        let (view, content, scroll) = match self.lists.get(&id) {
            Some(l) => (l.view, l.content, l.scroll),
            None => self.pages.get(&id).map(|p| (p.view, p.content, p.scroll))?,
        };
        let span = content - view.h;
        (view.w > 0.0 && view.h > 0.0 && span > 0.5).then_some((view, scroll, span))
    }

    /// What a scroll that leaves the focus where it is moves ([`Nav::scroll`]): the page or the list `focus` is
    /// in, where it can scroll, else the one under `scope` with the most to scroll. Its name, its view, how far it
    /// is scrolled and how far it can be.
    fn scroll_target(
        &self,
        focus: Option<&Key<A::Control>>,
        scope: Option<A::Part>,
    ) -> Option<(A::Control, Rect, f32, f32)> {
        let focused = focus.and_then(|key| match self.lists.contains_key(&key.id) {
            true => Some(key.id),
            false => self.page_of(key.id).map(|(page, _)| page),
        });
        let most = || {
            let ids = self
                .lists
                .keys()
                .chain(self.pages.keys())
                .copied()
                .filter(|id| within::<A>(*id, scope));
            // (Of two as far, the one first by name, so the choice doesn't change from one call to the next.)
            let spans = ids.filter_map(|id| self.scrolling(id).map(|(_, _, span)| (id, span)));
            spans
                .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                .map(|(id, _)| id)
        };
        let id = focused.filter(|id| self.scrolling(*id).is_some()).or_else(most)?;
        let (view, at, span) = self.scrolling(id)?;
        Some((id, view, at, span))
    }

    /// Every control's name and size, as laid out now (the screenshot pass's check that motion changes none).
    pub fn sizes(&self) -> Vec<(Key<A::Control>, (f32, f32))> {
        self.items
            .iter()
            .map(|(key, item)| (*key, (item.rect.w, item.rect.h)))
            .collect()
    }

    fn kind(&self, key: &Key<A::Control>) -> Option<Kind> {
        match self.lists.get(&key.id) {
            Some(_) => Some(Kind::List),
            None => self.items.get(key).map(|i| i.kind),
        }
    }

    /// Whether the focus can be on `key`: it exists, it is enabled and laid out; a list's row is one of its rows.
    fn holds(&self, key: &Key<A::Control>) -> bool {
        match self.lists.get(&key.id) {
            Some(l) => (0..l.rows).contains(&key.index),
            None => self
                .items
                .get(key)
                .is_some_and(|i| i.enabled && i.rect.w > 0.0 && i.rect.h > 0.0),
        }
    }

    /// Where `key` is: a control's rectangle, a list's row (what of it is in the list's view).
    pub fn rect(&self, key: &Key<A::Control>) -> Option<Rect> {
        match self.lists.get(&key.id) {
            Some(l) => {
                let row = l.row(key.index);
                let (top, bottom) = (row.y.max(l.view.y), row.bottom().min(l.view.bottom()));
                Some(Rect {
                    y: top,
                    h: (bottom - top).max(0.0),
                    ..row
                })
            }
            None => self.items.get(key).map(|i| i.rect),
        }
    }

    /// Where a page's or a list's view is.
    pub fn view(&self, id: A::Control) -> Option<Rect> {
        self.lists
            .get(&id)
            .map(|l| l.view)
            .or_else(|| self.pages.get(&id).map(|p| p.view))
    }

    /// The row of list `id` at height `y` in the window, as it is scrolled (it may be past its rows: below 0, or
    /// `rows` or more).
    pub fn row_at(&self, id: A::Control, y: f32) -> Option<i32> {
        let l = self.lists.get(&id).filter(|l| l.pitch > 0.0)?;
        Some(((y - l.view.y + l.scroll) / l.pitch).floor() as i32)
    }

    /// Where list `id`'s first row is in the window, as it is scrolled (above its view where it is scrolled down), and
    /// its rows' pitch.
    pub fn first_row(&self, id: A::Control) -> Option<(f32, f32)> {
        let l = self.lists.get(&id).filter(|l| l.pitch > 0.0)?;
        Some((l.view.y - l.scroll, l.pitch))
    }

    /// The row of list `id` at a point, which may be past its last; over or under the list, the one at that edge of
    /// its view. Or the control of that kind the point is on, or between two of them the one it is nearest.
    pub fn row_under(&self, id: A::Control, (x, y): (f32, f32)) -> Option<usize> {
        let Some(l) = self.lists.get(&id) else {
            let off = |r: Rect| (r.x - x).max(x - r.right()).max(r.y - y).max(y - r.bottom()).max(0.0);
            let shown = self
                .items
                .iter()
                .filter(|(k, i)| k.id == id && i.rect.w > 0.0 && i.rect.h > 0.0);
            let near = shown
                .map(|(k, i)| (k.index, off(i.rect)))
                .filter(|(_, off)| *off <= NEAR);
            let (index, _) = near.min_by(|a, b| a.1.total_cmp(&b.1))?;
            return usize::try_from(index).ok();
        };
        if !(l.view.x - NEAR..=l.view.right() + NEAR).contains(&x) {
            return None;
        }
        self.row_at(id, y.min(l.view.bottom() - 1.0).max(l.view.y))
            .and_then(|row| usize::try_from(row).ok())
    }

    /// Whether a point is over control or list `id`, or near it.
    pub fn over(&self, id: A::Control, (x, y): (f32, f32)) -> bool {
        let rect = self
            .lists
            .get(&id)
            .map(|l| l.view)
            .or_else(|| self.items.get(&Key::new(id, 0)).map(|i| i.rect));
        rect.is_some_and(|r| {
            (r.x - NEAR..=r.right() + NEAR).contains(&x) && (r.y - NEAR..=r.bottom() + NEAR).contains(&y)
        })
    }

    /// The list's row or the control at `(x, y)` in the window, if there is one there.
    pub fn at(&self, (x, y): (f32, f32)) -> Option<Key<A::Control>> {
        let inside = |r: &Rect| x >= r.x && x < r.right() && y >= r.y && y < r.bottom();
        let row = self.lists.iter().filter(|(_, l)| inside(&l.view)).find_map(|(&id, l)| {
            let row = match &l.grid {
                Some(_) => (0..l.rows).find(|&r| inside(&l.row(r))),
                None => self.row_at(id, y).filter(|r| (0..l.rows).contains(r)),
            };
            row.map(|r| Key::new(id, r))
        });
        row.or_else(|| {
            self.items
                .iter()
                .find(|(_, i)| i.rect.w > 0.0 && inside(&i.rect))
                .map(|(k, _)| *k)
        })
    }

    /// The page `id` is on, and its view.
    fn page_of(&self, id: A::Control) -> Option<(A::Control, Rect)> {
        let page = A::page(id)?;
        Some((page, self.pages.get(&page)?.view))
    }

    /// The control a direction moves the focus to from `key` (not a list's next row), under `scope`. Up and Down
    /// in a scrolling page go through its controls, those scrolled out of view too, before they leave it for what
    /// is beside it (the user: "it should scroll the entire length before moving to buttons underneath").
    fn next(
        &self,
        key: &Key<A::Control>,
        dir: Direction,
        scope: Option<A::Part>,
        row_of: &dyn Fn(A::Control) -> i32,
    ) -> Option<Key<A::Control>> {
        let from = self.rect(key)?;
        let candidates = self.candidates(scope, Some(key), row_of);
        let page = self.page_of(key.id).map(|(page, _)| page);
        let within = page
            .filter(|_| matches!(dir, Direction::Up | Direction::Down))
            .and_then(|page| {
                let inside: Vec<(Key<A::Control>, Rect)> = candidates
                    .iter()
                    .filter(|(k, _)| self.page_of(k.id).is_some_and(|(on, _)| on == page))
                    .cloned()
                    .collect();
                neighbor(from, dir, &inside)
            });
        within.or_else(|| neighbor(from, dir, &candidates))
    }

    /// What the focus can go to under `scope` from `from`: every control that holds it, and each list with
    /// rows, as its view (it is entered at the row `row_of` says). A page's controls scrolled out of its view
    /// are passed by, unless the focus is in that page already.
    fn candidates(
        &self,
        scope: Option<A::Part>,
        from: Option<&Key<A::Control>>,
        row_of: &dyn Fn(A::Control) -> i32,
    ) -> Vec<(Key<A::Control>, Rect)> {
        let from_page = from.and_then(|k| self.page_of(k.id)).map(|(page, _)| page);
        let mut out = Vec::new();
        for (key, item) in &self.items {
            if !within::<A>(key.id, scope) || !self.holds(key) || from == Some(key) {
                continue;
            }
            if let Some((page, view)) = self.page_of(key.id)
                && from_page != Some(page)
            {
                let middle = item.rect.center().1;
                if middle < view.y || middle > view.bottom() {
                    continue;
                }
            }
            out.push((*key, item.rect));
        }
        for (&id, list) in &self.lists {
            if !within::<A>(id, scope) || list.rows == 0 || from.is_some_and(|k| k.id == id) {
                continue;
            }
            out.push((Key::new(id, row_of(id).clamp(0, list.rows - 1)), list.view));
        }
        // (In an order that doesn't change from one call to the next: equal scores go to the same one.)
        out.sort_by(|a, b| {
            (a.1.y, a.1.x)
                .partial_cmp(&(b.1.y, b.1.x))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.id.cmp(&b.0.id))
        });
        out
    }
}

/// The neighbor of `from` in direction `dir` among `candidates`. One that lies in `from`'s beam (it overlaps
/// `from` across the direction: beside it, for Up and Down) is taken before any that doesn't; among those in
/// the beam the nearest along the direction, among the others the nearest counting the way across twice; of two
/// equally near, the one whose leading edge is nearest `from`'s.
pub fn neighbor<C: Copy>(from: Rect, dir: Direction, candidates: &[(Key<C>, Rect)]) -> Option<Key<C>> {
    const EDGE: f32 = 0.5;
    let mut best: Option<(bool, f32, f32, &Key<C>)> = None;
    for (key, c) in candidates {
        let (fx, fy) = from.center();
        let (cx, cy) = c.center();
        // Past `from` in the direction: its middle beyond `from`'s middle, its far edge beyond `from`'s.
        let (ahead, gap) = match dir {
            Direction::Down => (cy > fy + EDGE && c.bottom() > from.bottom() + EDGE, c.y - from.bottom()),
            Direction::Up => (cy < fy - EDGE && c.y < from.y - EDGE, from.y - c.bottom()),
            Direction::Right => (cx > fx + EDGE && c.right() > from.right() + EDGE, c.x - from.right()),
            Direction::Left => (cx < fx - EDGE && c.x < from.x - EDGE, from.x - c.right()),
        };
        if !ahead {
            continue;
        }
        let gap = gap.max(0.0);
        // How far apart the two are across the direction (0: they overlap, it is in the beam).
        let across = match dir {
            Direction::Up | Direction::Down => (c.x - from.right()).max(from.x - c.right()).max(0.0),
            Direction::Left | Direction::Right => (c.y - from.bottom()).max(from.y - c.bottom()).max(0.0),
        };
        let beam = across <= 0.0;
        let score = if beam { gap } else { gap + 2.0 * across };
        // Between two equally near, the one that starts where `from` does: under a wide item, the first of
        // the small ones in its row (Settings before Exit under REPLAYS), not the one nearest its middle.
        let off = match dir {
            Direction::Up | Direction::Down => (c.x - from.x).abs(),
            Direction::Left | Direction::Right => (c.y - from.y).abs(),
        };
        let better = match best {
            None => true,
            Some((b, s, o, _)) => {
                (beam && !b) || (beam == b && (score < s - 0.01 || ((score - s).abs() <= 0.01 && off < o - 0.01)))
            }
        };
        if better {
            best = Some((beam, score, off, key));
        }
    }
    best.map(|(_, _, _, key)| *key)
}

/// `candidates` in reading order: by rows from the top, each row from its left. Two are in one row when the
/// second's middle is within the first's height.
pub fn reading_order<C>(mut candidates: Vec<(Key<C>, Rect)>) -> Vec<Key<C>> {
    candidates.sort_by(|a, b| {
        a.1.center()
            .1
            .partial_cmp(&b.1.center().1)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut rows: Vec<Vec<(Key<C>, Rect)>> = Vec::new();
    for (key, rect) in candidates {
        match rows.last_mut() {
            Some(row) if rect.center().1 < row[0].1.bottom() && rect.y < row[0].1.bottom() => row.push((key, rect)),
            _ => rows.push(vec![(key, rect)]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.1.x.partial_cmp(&b.1.x).unwrap_or(std::cmp::Ordering::Equal));
    }
    rows.into_iter().flatten().map(|(key, _)| key).collect()
}

/// `order` (reading order) with the controls named in `zones` first, in that order, and the rest after them as
/// they were.
pub fn in_zones<C: Copy + PartialEq>(mut order: Vec<Key<C>>, zones: &[C]) -> Vec<Key<C>> {
    order.sort_by_key(|k| zones.iter().position(|z| *z == k.id).unwrap_or(zones.len()));
    order
}

/// What a key did to the focused control, for the app to pass to the screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Did<C> {
    /// Nothing the screen needs to hear of.
    Nothing,
    /// Enter, a click, a tap.
    Activate(Key<C>),
    /// Left or Right on a setting taken, a click on its arrow: -1 or 1.
    Step(Key<C>, i32),
    /// A field's text: as it is typed (`done` false), then as it is left (confirmed, or restored).
    Edit { key: Key<C>, text: String, done: bool },
}

/// A text field being edited: the text it had (Esc restores it) and the text it has.
struct Edit<C> {
    key: Key<C>,
    before: String,
    text: String,
}

/// What is open over the screen (a dialog, a menu, a list of choices): its part, and where the focus was under
/// it.
struct Scope<A: App> {
    part: A::Part,
    main: Key<A::Control>,
    under: Option<Key<A::Control>>,
}

/// The focus: where it is, where it was on each view, and what is open over the screen.
pub struct Nav<A: App> {
    registry: Rc<RefCell<Registry<A>>>,
    focus: Option<Key<A::Control>>,
    /// The focus is only somewhere: neither what is wanted nor the main control exists yet. It goes to either as
    /// soon as it does.
    stands_in: bool,
    /// Where the focus should be once that control exists (a screen just shown, a dialog just opened).
    wanted: Option<Key<A::Control>>,
    view: Option<A::View>,
    main: Option<Key<A::Control>>,
    memory: HashMap<A::View, Key<A::Control>>,
    /// Each list's last focused row.
    rows: HashMap<A::Control, i32>,
    scopes: Vec<Scope<A>>,
    edit: Option<Edit<A::Control>>,
    /// The setting taken (Enter on a stepper): Left and Right change it until it is let go or the focus leaves it.
    grab: Option<Key<A::Control>>,
    edit_seq: i32,
    reveal_seq: i32,
    /// A keyboard or a pad was the last thing used (the cursor shows), and which.
    shown: bool,
    pad: bool,
    /// What the UI was last told: the focus and its place.
    told: Option<(Key<A::Control>, Rect)>,
    /// Where the cursor is drawn: on its way to the focus's place, and when it was last moved.
    drawn: Option<(Rect, Option<web_time::Instant>)>,
    /// The focus was put somewhere by the app: it is scrolled into view once it is there.
    reveal_due: bool,
    /// The next reveal puts the control at its page's top, this far below it, rather than just in view.
    reveal_top: Option<f32>,
    /// Where what has the focus was as the UI began to be laid out anew ([`Nav::laid_out_anew`]): it is scrolled into
    /// view once it has moved.
    moving: Option<Rect>,
    /// A dialog opened on its text field ([`Nav::open_editing`]): the field's edit begins once the focus is on it.
    edit_due: bool,
    /// The screen shown is leaving: the focus waits for the next one's controls, on nothing meanwhile.
    held: bool,
    /// The presses of Enter on a control, counted for the UI (the control flashes, the cursor snaps in).
    presses: i32,
    /// The view shown keeps no cursor of its own ([`Nav::bare`]).
    bare: bool,
}

impl<A: App> Default for Nav<A> {
    fn default() -> Self {
        Nav::new()
    }
}

impl<A: App> Nav<A> {
    pub fn new() -> Self {
        Nav {
            registry: Rc::new(RefCell::new(Registry::default())),
            focus: None,
            stands_in: false,
            wanted: None,
            view: None,
            main: None,
            memory: HashMap::new(),
            rows: HashMap::new(),
            scopes: Vec::new(),
            edit: None,
            grab: None,
            edit_seq: 0,
            reveal_seq: 0,
            shown: false,
            pad: false,
            told: None,
            drawn: None,
            reveal_due: false,
            reveal_top: None,
            moving: None,
            edit_due: false,
            held: false,
            presses: 0,
            bare: false,
        }
    }

    /// `wake` is called whenever a control came, went or moved: [`Nav::settle`] is due then. (For an app that
    /// doesn't settle each frame.)
    pub fn waking(wake: impl Fn() + 'static) -> Self {
        let nav = Nav::new();
        nav.registry.borrow_mut().wake = Some(Rc::new(wake));
        nav
    }

    /// The registry, for the UI's callbacks to fill.
    pub fn registry(&self) -> Rc<RefCell<Registry<A>>> {
        self.registry.clone()
    }

    /// Where the cursor is: the focused control's place, as the UI was last told it.
    pub fn cursor(&self) -> Option<Rect> {
        self.told.as_ref().map(|(_, rect)| *rect)
    }

    /// The focused control.
    pub fn focused(&self) -> Option<&Key<A::Control>> {
        self.focus.as_ref()
    }

    /// Where the focus is going, or else where it is.
    pub fn going(&self) -> Option<&Key<A::Control>> {
        self.wanted.as_ref().or(self.focus.as_ref())
    }

    /// Where the focused control is.
    pub fn focused_rect(&self) -> Option<Rect> {
        self.focus.as_ref().and_then(|k| self.registry.borrow().rect(k))
    }

    /// The part the keys are held to: what is open over the screen, if anything is.
    fn scope(&self) -> Option<A::Part> {
        self.scopes.last().map(|s| s.part)
    }

    /// A view is shown (a screen, or a part of one that replaces the rest: a lobby, an editor's tab): the
    /// focus goes where it last was on it, else to `main`, its main control. The view left keeps its own.
    pub fn enter(&mut self, view: impl Into<A::View>, main: A::Control) {
        let view = view.into();
        if self.view.as_ref() == Some(&view) {
            return;
        }
        self.edit = None;
        self.grab = None;
        let left = match self.scopes.first() {
            Some(scope) => scope.under,
            None => self.leave(),
        };
        if let Some((view, key)) = self.view.take().zip(left) {
            self.memory.insert(view, key);
        }
        self.scopes.clear();
        self.bare = false;
        self.main = Some(Key::new(main, 0));
        self.focus = None;
        self.wanted = self.memory.get(&view).copied().or(self.main);
        self.view = Some(view);
    }

    /// The focus leaves where it is, to come back later: to where it was going, if it hadn't landed yet (a dialog
    /// can open as the app starts, or as a screen changes).
    fn leave(&mut self) -> Option<Key<A::Control>> {
        let focus = self.focus.take().filter(|_| !self.stands_in);
        self.wanted.take().or(focus)
    }

    /// The view just entered shows no cursor of its own (a replay's viewer, whose keys are all its own:
    /// `Screen::claim`): the cursor shows only over a scope opened on it (a menu, a dialog, the export mode).
    pub fn bare(&mut self) {
        self.bare = true;
    }

    /// `part` opens over the screen, the focus on `main`. Until it closes the keys reach its controls alone.
    pub fn open(&mut self, part: A::Part, main: Key<A::Control>) {
        if self.scopes.iter().any(|s| s.part == part) {
            return;
        }
        self.edit = None;
        self.grab = None;
        let under = self.leave();
        self.scopes.push(Scope { part, main, under });
        self.rows.insert(main.id, main.index);
        self.wanted = Some(main);
        self.reveal_due = true;
    }

    /// A dialog opens on its text field `main` (a build's name, an address): as [`Nav::open`], and the field is
    /// edited as soon as the focus is on it, its text all selected, so what is typed replaces it (the user:
    /// "you should auto focus the primary text field on dialogs that pop up").
    pub fn open_editing(&mut self, part: A::Part, main: Key<A::Control>) {
        self.open(part, main);
        self.edit_due = true;
    }

    /// `part` closes: the focus goes back where it was under it.
    pub fn close(&mut self, part: A::Part) {
        let Some(at) = self.scopes.iter().position(|s| s.part == part) else {
            return;
        };
        self.edit = None;
        self.grab = None;
        let under = self.scopes[at].under;
        self.scopes.truncate(at);
        self.focus = None;
        self.wanted = under;
        self.edit_due = false;
    }

    /// Whether `part` is open.
    pub fn is_open(&self, part: A::Part) -> bool {
        self.scopes.iter().any(|s| s.part == part)
    }

    /// Put the focus on a control (once it exists, if it doesn't yet), scrolled into view.
    pub fn focus(&mut self, id: A::Control, index: i32) {
        self.edit = None;
        self.reveal_due = true;
        self.rows.insert(id, index);
        let key = Key::new(id, index);
        if within::<A>(id, self.scope()) && self.registry.borrow().holds(&key) {
            self.take(key);
        } else {
            self.wanted = Some(key);
        }
    }

    /// Put the focus on a control, once it exists, at the top of its scrolling page with `room` above it (a
    /// section's title).
    pub fn focus_at_top(&mut self, id: A::Control, index: i32, room: f32) {
        self.focus(id, index);
        self.reveal_top = Some(room);
    }

    /// Put the focus on a control if it is there now.
    pub fn focus_now(&mut self, ui: &A::Ui, id: A::Control) {
        self.focus_first(ui, &[id]);
    }

    /// The row the focus comes to list `id` at, the next time it comes from outside it: where the row is the
    /// screen's to say, not the one the focus last left (a box of a code's characters).
    pub fn set_row(&mut self, id: A::Control, row: i32) {
        self.rows.insert(id, row);
    }

    fn take(&mut self, key: Key<A::Control>) {
        if self.registry.borrow().lists.contains_key(&key.id) {
            self.rows.insert(key.id, key.index);
        }
        if self.focus.as_ref() != Some(&key) {
            self.grab = None;
        }
        self.focus = Some(key);
        self.stands_in = false;
        self.wanted = None;
    }

    /// Whether the focused control is a setting taken: Left and Right change it.
    pub fn grabbed(&self) -> bool {
        self.grab.is_some() && self.grab == self.focus
    }

    /// The setting taken is let go: the arrows move on again.
    pub fn let_go(&mut self) {
        self.grab = None;
    }

    /// While the screen shown leaves (`held`), the focus is on nothing: it goes to the next screen's control once
    /// that exists, never to one of the screen leaving.
    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    /// Whether the focus is waiting for a control that doesn't exist yet (a screen just shown).
    pub fn waiting(&self) -> bool {
        self.focus.is_none() && self.wanted.is_some()
    }

    /// Enter was pressed on the focused control: the UI is told, for the control's flash and the cursor's snap.
    pub fn pressed(&mut self, ui: &A::Ui) {
        // (Used, it is where the focus is meant to be.)
        self.stands_in = false;
        self.wanted = None;
        self.presses += 1;
        A::press(ui, self.presses);
    }

    /// A keyboard (`pad` false) or a pad was used: the cursor shows, the hints are that device's.
    pub fn used_keys(&mut self, pad: bool) {
        self.shown = true;
        self.pad = pad;
    }

    /// The pointer was used: the cursor hides.
    pub fn used_pointer(&mut self) {
        self.shown = false;
    }

    /// Show or hide the cursor whatever was used (the screenshot pass).
    pub fn show_cursor(&mut self, shown: bool, pad: bool) {
        self.shown = shown;
        self.pad = pad;
    }

    /// Whether a pad was the last of keyboard and pad used.
    pub fn pad(&self) -> bool {
        self.pad
    }

    /// Whether the keys (or a pad) were the last thing used, rather than the pointer.
    pub fn by_keys(&self) -> bool {
        self.shown
    }

    /// Whether the pointer was the last thing used (the cursor is hidden): a click on a list's row may choose it
    /// where Enter acts on it.
    pub fn pointing(&self) -> bool {
        !self.shown
    }

    fn row_of(&self) -> impl Fn(A::Control) -> i32 + '_ {
        |id| self.rows.get(&id).copied().unwrap_or(0)
    }

    /// Where the focus should go now: what is wanted, if it exists; else where it is, if that still does (a list
    /// whose rows went: its last row); else the main control. With none of them there, where it can stand until
    /// one is (`true`): the first in reading order.
    fn settled(&self) -> Option<(Key<A::Control>, bool)> {
        let registry = self.registry.borrow();
        let scope = self.scope();
        let fits = |key: &Key<A::Control>| within::<A>(key.id, scope) && registry.holds(key);
        let focus = self.focus.filter(|_| !self.stands_in);
        let shrunk = || {
            let key = focus.filter(|k| within::<A>(k.id, scope))?;
            let rows = registry.lists.get(&key.id)?.rows;
            (rows > 0).then(|| Key::new(key.id, key.index.clamp(0, rows - 1)))
        };
        let main = || self.scopes.last().map(|s| s.main).or(self.main);
        self.wanted
            .filter(|k| fits(k))
            .or_else(|| focus.filter(|k| fits(k)))
            .or_else(shrunk)
            .or_else(|| main().filter(|k| fits(k)))
            .map(|key| (key, false))
            .or_else(|| {
                let order = reading_order(registry.candidates(scope, None, &self.row_of()));
                Some((order.into_iter().next()?, true))
            })
    }

    /// Keep the one focus: it goes where it should be now. Whether that is where it is meant to be, nothing more
    /// being wanted.
    fn land(&mut self) -> bool {
        let Some((key, stands_in)) = self.settled().filter(|_| !self.held) else {
            self.focus = None;
            self.grab = None;
            return false;
        };
        // (What was wanted stays wanted: it may exist a moment later.)
        let wanted = self.wanted.filter(|w| *w != key);
        self.take(key);
        (self.wanted, self.stands_in) = (wanted, stands_in);
        wanted.is_none() && !stands_in
    }

    /// Keep the one focus: if it is on nothing that exists (a screen just shown, a control gone), it goes to the
    /// control wanted, else the view's main control, else the first in reading order. Then tell the UI the focus,
    /// and where the cursor is. With `glide`, the time now, it goes a share of the way to the focused control each
    /// frame (most of it in a tenth of a second), so a control that is itself moving is followed; without, it is
    /// there at once. The focus, when it moved to another control.
    pub fn settle(&mut self, ui: &A::Ui, glide: Option<web_time::Instant>) -> Option<Key<A::Control>> {
        let before = self.told.map(|(k, _)| k);
        if self.land() {
            if std::mem::take(&mut self.reveal_due) {
                self.reveal(ui);
            }
            if std::mem::take(&mut self.edit_due) && self.on_field() {
                self.begin_edit(ui, "");
            }
        }
        let rect = self.focused_rect();
        if self.moving.is_some() && rect.is_some() && rect != self.moving {
            self.moving = None;
            self.reveal(ui);
        }
        self.told = self.focus.zip(rect);
        let shown = self.shown && !(self.bare && self.scopes.is_empty()) && rect.is_some_and(|r| r.h > 0.0);
        // The cursor: toward the focus's place, or there at once where it wasn't showing.
        const GLIDE: f32 = 0.032;
        let cursor = rect.map(|to| match (self.drawn, glide) {
            (Some((at, Some(last))), Some(now)) if shown => {
                let share = 1.0 - (-now.saturating_duration_since(last).as_secs_f32() / GLIDE).exp();
                let toward = |a: f32, b: f32| if (b - a).abs() < 0.3 { b } else { a + (b - a) * share };
                Rect {
                    x: toward(at.x, to.x),
                    y: toward(at.y, to.y),
                    w: toward(at.w, to.w),
                    h: toward(at.h, to.h),
                }
            }
            _ => to,
        });
        self.drawn = cursor.filter(|_| shown).map(|at| (at, glide));
        A::tell(
            ui,
            Focus {
                key: self.focus.filter(|_| rect.is_some()),
                cursor,
                shown,
                pad: self.pad,
                editing: self.edit.is_some(),
                grabbed: self.grabbed(),
            },
        );
        self.told.map(|(k, _)| k).filter(|k| Some(*k) != before)
    }

    /// The UI is about to be laid out at another scale: what has the focus is scrolled into view again once it has
    /// its new place.
    pub fn laid_out_anew(&mut self) {
        self.moving = self.going().and_then(|key| self.registry.borrow().rect(key));
    }

    /// Ask the page or the list the focus is in to scroll it into view (after a key moved it; a click is on
    /// what is in view already).
    fn reveal(&mut self, ui: &A::Ui) {
        let Some(key) = &self.focus else { return };
        let registry = self.registry.borrow();
        let (name, view, at, rect) = match registry.lists.get(&key.id) {
            Some(l) => (key.id, l.view, l.row(key.index), l.shown_for(key.index)),
            None => {
                let (Some((name, view)), Some(rect)) = (registry.page_of(key.id), registry.rect(key)) else {
                    return;
                };
                // The page's first control shows the page's start, and its last the end (a note under it, the
                // room under that): the page clamps what is asked.
                // Otherwise there is room for the group's title over a control at the view's top.
                let others = || {
                    registry
                        .items
                        .iter()
                        .filter(|(k, _)| *k != key && A::page(k.id) == Some(name))
                        .map(|(_, item)| item.rect.y)
                };
                let above = if others().all(|y| y > rect.y) { 10_000.0 } else { 12.0 };
                let below = if others().all(|y| y < rect.y) { 10_000.0 } else { 12.0 };
                (
                    name,
                    view,
                    rect,
                    Rect {
                        y: rect.y - above,
                        h: rect.h + above + below,
                        ..rect
                    },
                )
            }
        };
        drop(registry);
        if let Some(room) = self.reveal_top.take() {
            // (From the control itself, without the room given it above.)
            let dy = at.y - room - view.y;
            if dy.abs() > 0.5 {
                self.ask_scroll(ui, name, dy, true);
            }
            return;
        }
        let dy = if rect.y < view.y {
            rect.y - view.y
        } else if rect.bottom() > view.bottom() {
            (rect.bottom() - view.bottom()).min(rect.y - view.y)
        } else {
            return;
        };
        self.ask_scroll(ui, name, dy, true);
    }

    /// Ask the page or the list `id` to scroll by `dy`, slid there or at once (the UI clamps it to its ends).
    fn ask_scroll(&mut self, ui: &A::Ui, id: A::Control, dy: f32, slides: bool) {
        self.reveal_seq += 1;
        A::scroll(ui, id, dy, slides, self.reveal_seq);
    }

    /// A scroll that leaves the focus where it is (the right stick; Shift with Page Up, Page Down, Home or End), of
    /// the page or the list the focus is in where it can scroll, else of the one under the scope open that has the
    /// most to scroll. True if it moved.
    pub fn scroll(&mut self, ui: &A::Ui, by: Scroll) -> bool {
        let (id, dy) = {
            let registry = self.registry.borrow();
            let Some((id, view, at, span)) = registry.scroll_target(self.focus.as_ref(), self.scope()) else {
                return false;
            };
            let to = by.to(at, span, view.h);
            if (to - at).abs() < 0.01 {
                return false;
            }
            (id, to - at)
        };
        self.ask_scroll(ui, id, dy, !matches!(by, Scroll::By(_)));
        true
    }

    /// The list `id` back at its top, as its rows changed under it (a search typed): scrolled to its first row,
    /// slid there as a reveal is, and entered at it next. The focus doesn't move.
    pub fn list_to_top(&mut self, ui: &A::Ui, id: A::Control) {
        self.rows.insert(id, 0);
        let scroll = self.registry.borrow().lists.get(&id).map_or(0.0, |l| l.scroll);
        if scroll <= 0.0 {
            return;
        }
        self.ask_scroll(ui, id, -scroll, true);
    }

    /// Scroll the list `id`'s row `index` into view, slid there as a reveal is, and enter the list at it next,
    /// without moving the focus (the replay viewer's queue, at the replay watched). False if the list isn't laid
    /// out yet.
    pub fn reveal_row(&mut self, ui: &A::Ui, id: A::Control, index: i32) -> bool {
        self.rows.insert(id, index);
        let dy = {
            let registry = self.registry.borrow();
            let Some(l) = registry.lists.get(&id) else { return false };
            let row = l.shown_for(index);
            if row.y < l.view.y {
                row.y - l.view.y
            } else if row.bottom() > l.view.bottom() {
                row.bottom() - l.view.bottom()
            } else {
                return true;
            }
        };
        self.ask_scroll(ui, id, dy, true);
        true
    }

    /// Scroll the page `id`'s control into view at its top (a settings group jumped to), without moving the
    /// focus.
    pub fn reveal_at_top(&mut self, ui: &A::Ui, id: A::Control, index: i32, room: f32) {
        let (name, dy) = {
            let registry = self.registry.borrow();
            let (Some((name, view)), Some(rect)) = (registry.page_of(id), registry.rect(&Key::new(id, index))) else {
                return;
            };
            (name, rect.y - room - view.y)
        };
        self.ask_scroll(ui, name, dy, true);
    }

    /// An arrow: the focus goes to the neighbor in that direction, a list's row to the next one. On a setting
    /// taken Left and Right change its value instead ([`Did::Step`]); Up and Down let it go and move on.
    pub fn go(&mut self, ui: &A::Ui, dir: Direction) -> Did<A::Control> {
        let Some(key) = self.focus else { return Did::Nothing };
        let step = match dir {
            Direction::Left => -1,
            Direction::Right => 1,
            _ => 0,
        };
        let grabbed = self.grabbed();
        if step == 0 {
            self.grab = None;
        }
        let next = {
            let registry = self.registry.borrow();
            if step != 0 && grabbed {
                return Did::Step(key, step);
            }
            // A list's rows first.
            let list = registry.lists.get(&key.id);
            let row = list.and_then(|l| l.step(key.index, dir)).map(|to| Key::new(key.id, to));
            row.or_else(|| registry.next(&key, dir, self.scope(), &self.row_of()))
        };
        if let Some(next) = next {
            self.take(next);
            self.reveal(ui);
        }
        Did::Nothing
    }

    /// Tab (or Shift+Tab, `back`): the next control in reading order, around from the last to the first.
    pub fn tab(&mut self, ui: &A::Ui, back: bool) {
        self.tab_in(ui, back, &[]);
    }

    /// Tab as [`Nav::tab`], through the controls named in `zones` first, in that order (a list by its name),
    /// then the rest in reading order: a screen whose parts read in an order their places don't (Play's zones).
    pub fn tab_in(&mut self, ui: &A::Ui, back: bool, zones: &[A::Control]) {
        let order = in_zones(
            reading_order(self.registry.borrow().candidates(self.scope(), None, &self.row_of())),
            zones,
        );
        if order.is_empty() {
            return;
        }
        // (A list is one stop: its row is found by the list's name.)
        let at = self.focus.as_ref().and_then(|k| {
            order
                .iter()
                .position(|o| o == k || (o.id == k.id && self.registry.borrow().lists.contains_key(&k.id)))
        });
        let next = match (at, back) {
            (Some(at), false) => (at + 1) % order.len(),
            (Some(at), true) => (at + order.len() - 1) % order.len(),
            (None, false) => 0,
            (None, true) => order.len() - 1,
        };
        self.take(order[next]);
        self.reveal(ui);
    }

    /// Put the focus on the first of `ids` that can take it now (a list on its row), scrolled into view. False if
    /// none can.
    pub fn focus_first(&mut self, ui: &A::Ui, ids: &[A::Control]) -> bool {
        let to = {
            let row_of = self.row_of();
            ids.iter()
                .map(|&id| Key::new(id, row_of(id)))
                .find(|key| self.registry.borrow().holds(key))
        };
        let Some(to) = to else { return false };
        self.edit = None;
        self.take(to);
        self.reveal(ui);
        true
    }

    /// A list's page up or down (`page`), or its first or last row (`by` past its end). On anything else, what can
    /// scroll does.
    pub fn rows(&mut self, ui: &A::Ui, by: i32, page: bool) {
        let to = self.focus.and_then(|key| {
            let registry = self.registry.borrow();
            let l = registry.lists.get(&key.id).filter(|l| l.rows > 0)?;
            let by = if page {
                let lines = ((l.view.h / l.pitch.max(1.0)).floor() as i32 - 1).max(1);
                by.saturating_mul(lines * l.grid.as_ref().map_or(1, |g| g.columns))
            } else {
                by
            };
            Some(Key::new(key.id, key.index.saturating_add(by).clamp(0, l.rows - 1)))
        });
        match to {
            Some(to) => {
                self.take(to);
                self.reveal(ui);
            }
            None => {
                self.scroll(
                    ui,
                    match (page, by < 0) {
                        (true, _) => Scroll::Page(by.signum()),
                        (false, true) => Scroll::Top,
                        (false, false) => Scroll::Bottom,
                    },
                );
            }
        }
    }

    /// Enter: the focused control is activated, a setting taken or let go, a field's edit begun.
    pub fn confirm(&mut self, ui: &A::Ui) -> Did<A::Control> {
        let Some(key) = self.focus else { return Did::Nothing };
        match self.registry.borrow().kind(&key) {
            Some(Kind::Field) => {}
            Some(Kind::Stepper) => {
                self.grab = if self.grabbed() { None } else { Some(key) };
                return Did::Nothing;
            }
            Some(_) => return Did::Activate(key),
            None => return Did::Nothing,
        }
        self.begin_edit(ui, "");
        Did::Nothing
    }

    /// A click or a tap on a control: as Enter on it.
    pub fn clicked(&mut self, ui: &A::Ui, id: A::Control, index: i32) -> Did<A::Control> {
        let key = Key::new(id, index);
        if self.registry.borrow().kind(&key) == Some(Kind::Field) {
            if self.focus.as_ref() != Some(&key) {
                self.take(key);
            }
            if self.edit.is_none() {
                self.begin_edit(ui, "");
            }
            return Did::Nothing;
        }
        Did::Activate(key)
    }

    /// The pointer went down on a control: the focus goes there (an edit elsewhere is confirmed first:
    /// [`Did::Edit`]).
    pub fn pointed(&mut self, id: A::Control, index: i32) -> Did<A::Control> {
        let key = Key::new(id, index);
        if !within::<A>(key.id, self.scope()) || !self.registry.borrow().holds(&key) {
            return Did::Nothing;
        }
        let did = if self.edit.as_ref().is_some_and(|e| e.key != key) {
            self.end_edit(true)
        } else {
            Did::Nothing
        };
        self.take(key);
        did
    }

    // ---- A field's edit ---------------------------------------------------------------------------------

    /// Whether a field is being edited.
    pub fn editing(&self) -> bool {
        self.edit.is_some()
    }

    /// Whether the focus is on a field (a typed letter starts editing it).
    pub fn on_field(&self) -> bool {
        self.focus
            .as_ref()
            .is_some_and(|k| self.registry.borrow().kind(k) == Some(Kind::Field))
    }

    /// Start editing the focused field: with `seed` in place of its text (the letter typed), or with its own
    /// text, all selected (`seed` empty).
    pub fn begin_edit(&mut self, ui: &A::Ui, seed: &str) {
        let Some(key) = self.focus else { return };
        self.edit = Some(Edit {
            key,
            before: String::new(),
            text: seed.to_string(),
        });
        self.edit_seq += 1;
        // (The field is told it is the one focused now, not as the focus settles: a click's focus and its edit can
        // come together, and the field begins its edit only if it is focused as the edit begins.)
        A::edit(ui, key, seed, self.edit_seq);
    }

    /// The field says the text it had as its edit began. With a letter typed to begin it, that letter is its
    /// first change.
    pub fn edit_began(&mut self, before: &str) -> Did<A::Control> {
        let Some(e) = &mut self.edit else { return Did::Nothing };
        e.before = before.to_string();
        if e.text.is_empty() {
            e.text = before.to_string();
            return Did::Nothing;
        }
        Did::Edit {
            key: e.key,
            text: e.text.clone(),
            done: false,
        }
    }

    /// The field's text changed.
    pub fn edited(&mut self, text: &str) -> Did<A::Control> {
        let Some(e) = &mut self.edit else { return Did::Nothing };
        e.text = text.to_string();
        Did::Edit {
            key: e.key,
            text: e.text.clone(),
            done: false,
        }
    }

    /// The field being edited: where it is, its text as it stands, and whether that is the text the field had (all
    /// of it selected as the edit begins) rather than a letter typed to begin it.
    pub fn edited_field(&self) -> Option<(Rect, String, bool)> {
        let e = self.edit.as_ref()?;
        let rect = self.registry.borrow().rect(&e.key)?;
        Some((rect, e.text.clone(), e.text == e.before))
    }

    /// The edit ends: its text confirmed (`keep`), or the text it had restored.
    pub fn end_edit(&mut self, keep: bool) -> Did<A::Control> {
        let Some(e) = self.edit.take() else { return Did::Nothing };
        Did::Edit {
            text: if keep { e.text } else { e.before },
            key: e.key,
            done: true,
        }
    }
}

#[cfg(test)]
mod tests;
