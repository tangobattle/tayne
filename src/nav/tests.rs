use super::*;
use crate::nav::{GridCell, GridLine};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum C {
    Tab,
    New,
    Edit,
    Save,
    Builds,
    Join,
    Delay,
    Name,
    Settings,
    SetFirst,
    SetName,
    SetLast,
    DialogYes,
    DialogField,
    Rows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum P {
    Settings,
    Dialog,
}

/// An app whose UI remembers what it was told.
struct Fake;

#[derive(Default)]
struct Ui {
    focus: RefCell<Option<Focus<C>>>,
    scrolls: RefCell<Vec<(C, f32, bool)>>,
    edits: RefCell<Vec<(Key<C>, String)>>,
    presses: Cell<i32>,
}

impl App for Fake {
    type Control = C;
    type Part = P;
    type View = String;
    type Ui = Ui;

    fn part(id: C) -> Option<P> {
        match id {
            C::Settings | C::SetFirst | C::SetName | C::SetLast => Some(P::Settings),
            C::DialogYes | C::DialogField | C::Rows => Some(P::Dialog),
            _ => None,
        }
    }

    fn page(id: C) -> Option<C> {
        (Fake::part(id) == Some(P::Settings)).then_some(C::Settings)
    }

    fn connect(_: &Ui, _: Rc<RefCell<Registry<Fake>>>) {}

    fn tell(ui: &Ui, focus: Focus<C>) {
        *ui.focus.borrow_mut() = Some(focus);
    }

    fn press(ui: &Ui, seq: i32) {
        ui.presses.set(seq);
    }

    fn scroll(ui: &Ui, id: C, dy: f32, slides: bool, _: i32) {
        ui.scrolls.borrow_mut().push((id, dy, slides));
    }

    fn edit(ui: &Ui, key: Key<C>, seed: &str, _: i32) {
        ui.edits.borrow_mut().push((key, seed.to_string()));
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

fn key(id: C) -> Key<C> {
    Key::new(id, 0)
}

/// What is on the screen, and stays while this is kept.
struct Screen {
    nav: Nav<Fake>,
    ui: Ui,
}

impl Screen {
    fn new() -> Screen {
        Screen {
            nav: Nav::new(),
            ui: Ui::default(),
        }
    }

    fn add(&self, id: C, kind: Kind, at: Rect) -> ModelRc<i32> {
        let r = self.nav.registry();
        let token = Registry::register(&r, id, 0, kind);
        Registry::place(&r, id, 0, at, true);
        token
    }

    fn list(&self, id: C, at: Rect, rows: i32, pitch: f32, scroll: f32) -> ModelRc<i32> {
        let r = self.nav.registry();
        let token = Registry::register(&r, id, 0, Kind::List);
        Registry::page(&r, id, at, rows as f32 * pitch, scroll);
        Registry::list(&r, id, rows, pitch, pitch - 2.0, scroll, at.w - 12.0);
        token
    }

    fn page(&self, id: C, at: Rect, content: f32, scroll: f32) -> ModelRc<i32> {
        let r = self.nav.registry();
        let token = Registry::register(&r, id, 0, Kind::Page);
        Registry::page(&r, id, at, content, scroll);
        token
    }

    fn settle(&mut self) -> Option<Key<C>> {
        self.nav.settle(&self.ui, None)
    }

    fn focused(&self) -> Option<C> {
        self.nav.focused().map(|k| k.id)
    }

    fn told(&self) -> Focus<C> {
        self.ui.focus.borrow().expect("told")
    }
}

fn at(id: C, x: f32, y: f32, w: f32, h: f32) -> (Key<C>, Rect) {
    (key(id), rect(x, y, w, h))
}

fn from(all: &[(Key<C>, Rect)], id: C, dir: Direction) -> Option<C> {
    let me = all.iter().find(|(k, _)| k.id == id).unwrap().1;
    let others: Vec<_> = all.iter().filter(|(k, _)| k.id != id).cloned().collect();
    neighbor(me, dir, &others).map(|k| k.id)
}

/// A screen of builds: a list with a button over it, the chosen build beside it, a row of ways to play under both.
fn play() -> Vec<(Key<C>, Rect)> {
    vec![
        at(C::New, 32.0, 88.0, 140.0, 40.0),
        at(C::Edit, 1064.0, 112.0, 120.0, 40.0),
        at(C::Builds, 32.0, 140.0, 400.0, 496.0),
        at(C::Name, 456.0, 652.0, 208.0, 40.0),
        at(C::Join, 816.0, 652.0, 120.0, 40.0),
    ]
}

#[test]
fn arrows_find_the_neighbor_in_their_direction() {
    let p = play();
    assert_eq!(from(&p, C::New, Direction::Down), Some(C::Builds));
    assert_eq!(from(&p, C::New, Direction::Right), Some(C::Edit));
    assert_eq!(from(&p, C::Builds, Direction::Down), Some(C::Name));
    assert_eq!(from(&p, C::Name, Direction::Right), Some(C::Join));
    assert_eq!(from(&p, C::Join, Direction::Left), Some(C::Name));
    assert_eq!(from(&p, C::Join, Direction::Down), None);
}

/// One that is straight ahead is taken before a nearer one that is off to the side.
#[test]
fn the_beam_comes_first() {
    let all = [
        at(C::New, 100.0, 100.0, 100.0, 40.0),
        at(C::Edit, 150.0, 400.0, 100.0, 40.0),
        at(C::Join, 260.0, 150.0, 100.0, 40.0),
    ];
    assert_eq!(from(&all, C::New, Direction::Down), Some(C::Edit));
}

/// Tab goes by rows from the top, each from its left, whatever order the controls were made in; or by the zones a
/// screen gives.
#[test]
fn tab_follows_reading_order_or_the_zones() {
    let mut all = play();
    all.reverse();
    let ids = |keys: Vec<Key<C>>| keys.into_iter().map(|k| k.id).collect::<Vec<_>>();
    assert_eq!(
        ids(reading_order(all.clone())),
        [C::New, C::Edit, C::Builds, C::Name, C::Join]
    );
    let zones = [C::New, C::Builds, C::Edit];
    assert_eq!(
        ids(in_zones(reading_order(all), &zones)),
        [C::New, C::Builds, C::Edit, C::Name, C::Join]
    );
}

/// A control leaves the registry when the token it was given is dropped, and one made again before the old one went
/// stays. The app is woken by each.
#[test]
fn a_dropped_token_takes_its_control_out() {
    let woken = Rc::new(Cell::new(0));
    let w = woken.clone();
    let nav = Nav::<Fake>::waking(move || w.set(w.get() + 1));
    let r = nav.registry();
    let first = Registry::register(&r, C::Edit, 0, Kind::Button);
    Registry::place(&r, C::Edit, 0, rect(0.0, 0.0, 120.0, 40.0), true);
    assert_eq!(woken.get(), 2);
    assert!(r.borrow().holds(&key(C::Edit)));
    let second = Registry::register(&r, C::Edit, 0, Kind::Button);
    drop(first);
    assert!(r.borrow().holds(&key(C::Edit)), "made again: it stays");
    drop(second);
    assert!(!r.borrow().holds(&key(C::Edit)));
    assert_eq!(woken.get(), 5);
}

/// A list is entered at its remembered row, and a row's place is its place in the list's view as scrolled.
#[test]
fn a_list_is_one_stop_with_rows() {
    let s = Screen::new();
    let _keep = [
        s.list(C::Builds, rect(32.0, 160.0, 400.0, 200.0), 10, 54.0, 54.0),
        s.add(C::New, Kind::Button, rect(32.0, 100.0, 120.0, 40.0)),
    ];
    let r = s.nav.registry();
    let r = r.borrow();
    let candidates = r.candidates(None, Some(&key(C::New)), &|_| 3);
    assert_eq!(
        candidates,
        vec![(Key::new(C::Builds, 3), rect(32.0, 160.0, 400.0, 200.0))]
    );
    // Row 3 of a list scrolled by one row: two rows down from the view's top.
    assert_eq!(
        r.rect(&Key::new(C::Builds, 3)),
        Some(rect(32.0, 160.0 + 2.0 * 54.0, 388.0, 52.0))
    );
    assert!(r.holds(&Key::new(C::Builds, 9)) && !r.holds(&Key::new(C::Builds, 10)));
}

/// What a row being dragged is over: the rows at a list's edges past them, none beside it.
#[test]
fn a_point_is_on_a_row_of_a_scrolled_list() {
    let s = Screen::new();
    let _keep = [
        s.list(C::Builds, rect(100.0, 100.0, 200.0, 90.0), 10, 30.0, 30.0),
        s.add(C::Edit, Kind::Button, rect(400.0, 0.0, 50.0, 50.0)),
    ];
    let r = s.nav.registry();
    let r = r.borrow();
    assert_eq!(r.row_under(C::Builds, (150.0, 101.0)), Some(1));
    assert_eq!(r.row_under(C::Builds, (150.0, 170.0)), Some(3));
    assert_eq!(r.row_under(C::Builds, (150.0, 0.0)), Some(1));
    assert_eq!(r.row_under(C::Builds, (150.0, 900.0)), Some(3));
    assert_eq!(r.row_under(C::Builds, (400.0, 120.0)), None);
    assert_eq!(r.row_under(C::Edit, (410.0, 10.0)), Some(0));
    assert_eq!(r.row_under(C::Edit, (460.0, 10.0)), Some(0), "near it");
    assert_eq!(r.row_under(C::Edit, (480.0, 10.0)), None);
    assert!(r.over(C::Builds, (90.0, 195.0)));
    assert!(!r.over(C::Builds, (60.0, 120.0)));
}

/// A page's controls scrolled out of its view are passed by from outside it, and reached from inside it; Down goes
/// through them before it leaves for a button under the page that is nearer.
#[test]
fn a_page_is_gone_through_before_what_is_under_it() {
    let s = Screen::new();
    let _keep = [
        s.page(C::Settings, rect(40.0, 100.0, 400.0, 200.0), 500.0, 0.0),
        s.add(C::SetFirst, Kind::Button, rect(40.0, 250.0, 400.0, 44.0)),
        s.add(C::SetLast, Kind::Button, rect(40.0, 340.0, 400.0, 44.0)),
        s.add(C::Save, Kind::Button, rect(40.0, 310.0, 200.0, 24.0)),
    ];
    let r = s.nav.registry();
    let r = r.borrow();
    let ids = |from: C| {
        r.candidates(None, Some(&key(from)), &|_| 0)
            .into_iter()
            .map(|(k, _)| k.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(C::Save), [C::SetFirst]);
    assert_eq!(ids(C::SetFirst), [C::Save, C::SetLast]);
    let next = |from: C, dir| r.next(&key(from), dir, None, &|_| 0).map(|k| k.id);
    assert_eq!(next(C::SetFirst, Direction::Down), Some(C::SetLast));
    assert_eq!(next(C::SetLast, Direction::Up), Some(C::SetFirst));
}

/// A scroll that leaves the focus where it is moves the page or the list the focus is in, where that can scroll; else
/// the one under what is open with the most to scroll; else nothing.
#[test]
fn a_scroll_moves_what_the_focus_is_in_else_the_longest() {
    let s = Screen::new();
    let _keep = [
        s.list(C::Builds, rect(0.0, 0.0, 300.0, 400.0), 20, 50.0, 0.0),
        s.page(C::Settings, rect(0.0, 420.0, 900.0, 200.0), 500.0, 0.0),
        s.add(C::SetName, Kind::Field, rect(20.0, 440.0, 320.0, 40.0)),
        s.list(C::Rows, rect(100.0, 100.0, 300.0, 200.0), 13, 20.0, 0.0),
        s.add(C::Tab, Kind::Button, rect(0.0, 640.0, 100.0, 40.0)),
    ];
    let r = s.nav.registry();
    let r = r.borrow();
    let target = |focus: C, scope| {
        r.scroll_target(Some(&key(focus)), scope)
            .map(|(id, _, _, span)| (id, span))
    };
    assert_eq!(
        target(C::SetName, None),
        Some((C::Settings, 300.0)),
        "a page's control: its page"
    );
    assert_eq!(target(C::Tab, None), Some((C::Builds, 600.0)), "the longest");
    assert_eq!(
        target(C::Tab, Some(P::Dialog)),
        Some((C::Rows, 60.0)),
        "only under the part open"
    );
}

/// While something is open over the screen the focus goes to nothing outside it, and it comes back where it was.
#[test]
fn what_is_open_holds_the_focus_until_it_closes() {
    let mut s = Screen::new();
    let _keep = [
        s.add(C::New, Kind::Button, rect(0.0, 0.0, 100.0, 40.0)),
        s.add(C::Join, Kind::Button, rect(0.0, 100.0, 100.0, 40.0)),
        s.add(C::DialogYes, Kind::Button, rect(0.0, 50.0, 100.0, 40.0)),
    ];
    s.nav.enter("play", C::New);
    assert_eq!(s.settle(), Some(key(C::New)));
    s.nav.focus(C::Join, 0);
    s.settle();
    s.nav.open(P::Dialog, key(C::DialogYes));
    assert_eq!(s.settle(), Some(key(C::DialogYes)));
    assert_eq!(s.nav.pointed(C::New, 0), Did::Nothing);
    assert_eq!(s.focused(), Some(C::DialogYes));
    s.nav.close(P::Dialog);
    assert_eq!(s.settle(), Some(key(C::Join)));
    assert_eq!(s.settle(), None, "it didn't move");
}

/// A dialog that opens before the screen under it has its controls gives the focus back to where it was going.
#[test]
fn a_dialog_over_a_screen_still_coming_keeps_its_place() {
    let mut s = Screen::new();
    let _tab = s.add(C::Tab, Kind::Button, rect(0.0, 0.0, 100.0, 40.0));
    let _yes = s.add(C::DialogYes, Kind::Button, rect(0.0, 50.0, 100.0, 40.0));
    s.nav.enter("play", C::Join);
    s.settle();
    assert_eq!(s.focused(), Some(C::Tab), "it stands on what there is");
    s.nav.open(P::Dialog, key(C::DialogYes));
    s.settle();
    let _join = s.add(C::Join, Kind::Button, rect(0.0, 100.0, 100.0, 40.0));
    s.nav.close(P::Dialog);
    s.settle();
    assert_eq!(s.focused(), Some(C::Join));
}

/// Before a screen's own controls exist the focus stands on whatever does, and that isn't where it stays: with the
/// control it was last on disabled, it goes to the main one.
#[test]
fn a_stand_in_gives_way_to_the_main_control() {
    let mut s = Screen::new();
    let _tab = s.add(C::Tab, Kind::Button, rect(0.0, 0.0, 100.0, 40.0));
    let first = [
        s.add(C::Edit, Kind::Button, rect(0.0, 100.0, 100.0, 40.0)),
        s.add(C::Save, Kind::Button, rect(0.0, 200.0, 100.0, 40.0)),
    ];
    s.nav.enter("edit", C::Edit);
    s.settle();
    s.nav.focus(C::Save, 0);
    s.settle();
    s.nav.enter("play", C::Builds);
    drop(first);
    s.settle();
    assert_eq!(s.focused(), Some(C::Tab));
    // Back on it, before it is made; then made, with nothing to save.
    s.nav.enter("edit", C::Edit);
    s.settle();
    assert_eq!(s.focused(), Some(C::Tab));
    let _again = [
        s.add(C::Edit, Kind::Button, rect(0.0, 100.0, 100.0, 40.0)),
        s.add(C::Save, Kind::Button, rect(0.0, 200.0, 100.0, 40.0)),
    ];
    Registry::place(&s.nav.registry(), C::Save, 0, rect(0.0, 200.0, 100.0, 40.0), false);
    s.settle();
    assert_eq!(s.focused(), Some(C::Edit));
    // One that was moved to is where it stays.
    s.nav.focus(C::Tab, 0);
    s.settle();
    s.settle();
    assert_eq!(s.focused(), Some(C::Tab));
}

/// The arrows go past a setting until Enter takes it; then Left and Right change it, and Enter, Up or Down let it go.
#[test]
fn a_setting_is_taken_before_it_changes() {
    let mut s = Screen::new();
    let _keep = [
        s.add(C::Edit, Kind::Button, rect(0.0, 0.0, 100.0, 40.0)),
        s.add(C::Delay, Kind::Stepper, rect(120.0, 0.0, 100.0, 40.0)),
        s.add(C::Join, Kind::Button, rect(240.0, 0.0, 100.0, 40.0)),
        s.add(C::Save, Kind::Button, rect(120.0, 60.0, 100.0, 40.0)),
    ];
    s.nav.enter("lobby", C::Delay);
    s.settle();
    assert_eq!(s.nav.go(&s.ui, Direction::Right), Did::Nothing);
    assert_eq!(s.focused(), Some(C::Join));
    s.nav.go(&s.ui, Direction::Left);
    assert_eq!(s.nav.confirm(&s.ui), Did::Nothing);
    s.settle();
    assert!(s.told().grabbed);
    assert_eq!(s.nav.go(&s.ui, Direction::Right), Did::Step(key(C::Delay), 1));
    assert_eq!(s.nav.go(&s.ui, Direction::Left), Did::Step(key(C::Delay), -1));
    assert_eq!(s.focused(), Some(C::Delay));
    s.nav.confirm(&s.ui);
    assert!(!s.nav.grabbed());
    s.nav.confirm(&s.ui);
    s.nav.go(&s.ui, Direction::Down);
    assert_eq!((s.focused(), s.nav.grabbed()), (Some(C::Save), false));
}

/// The focus put on a page's control scrolls it into view: its first with the page's start, one asked to the top
/// there.
#[test]
fn what_the_app_focuses_is_scrolled_into_view() {
    let mut s = Screen::new();
    let _keep = [
        s.page(C::Settings, rect(0.0, 100.0, 400.0, 200.0), 900.0, 300.0),
        s.add(C::SetFirst, Kind::Button, rect(0.0, -180.0, 400.0, 40.0)),
        s.add(C::SetName, Kind::Button, rect(0.0, 400.0, 400.0, 40.0)),
        s.add(C::SetLast, Kind::Button, rect(0.0, 600.0, 400.0, 40.0)),
    ];
    s.nav.enter("settings", C::SetName);
    s.settle();
    s.nav.focus(C::SetName, 0);
    s.settle();
    // (12 of room under it.)
    assert_eq!(s.ui.scrolls.take(), [(C::Settings, 152.0, true)]);
    s.nav.focus_at_top(C::SetName, 0, 60.0);
    s.settle();
    assert_eq!(s.ui.scrolls.take(), [(C::Settings, 240.0, true)]);
    s.nav.focus(C::SetFirst, 0);
    s.settle();
    let first = s.ui.scrolls.take();
    assert!(
        first.len() == 1 && first[0].1 < -9_000.0,
        "to the page's start: {first:?}"
    );
}

/// Page Down on a list goes through its rows; elsewhere it scrolls what can scroll.
#[test]
fn pages_move_rows_or_scroll() {
    let mut s = Screen::new();
    let _keep = [
        s.list(C::Builds, rect(0.0, 0.0, 300.0, 200.0), 20, 50.0, 0.0),
        s.add(C::Join, Kind::Button, rect(0.0, 220.0, 100.0, 40.0)),
    ];
    s.nav.enter("play", C::Builds);
    s.settle();
    s.nav.rows(&s.ui, 1, true);
    assert_eq!(s.nav.focused(), Some(&Key::new(C::Builds, 3)));
    s.nav.rows(&s.ui, i32::MAX, false);
    assert_eq!(s.nav.focused(), Some(&Key::new(C::Builds, 19)));
    s.nav.rows(&s.ui, i32::MIN, false);
    assert_eq!(s.nav.focused(), Some(&Key::new(C::Builds, 0)));
    s.nav.focus(C::Join, 0);
    s.settle();
    s.ui.scrolls.take();
    s.nav.rows(&s.ui, 1, true);
    assert_eq!(s.ui.scrolls.take(), [(C::Builds, 144.0, true)]);
    s.nav.rows(&s.ui, i32::MAX, false);
    assert_eq!(s.ui.scrolls.take(), [(C::Builds, 800.0, true)]);
    assert_eq!(s.focused(), Some(C::Join));
}

/// A dialog's field is edited as it opens; Esc gives back what it had, a letter typed begins with it.
#[test]
fn a_field_is_edited_and_restored() {
    let mut s = Screen::new();
    let _keep = [
        s.add(C::Name, Kind::Field, rect(0.0, 0.0, 100.0, 40.0)),
        s.add(C::DialogField, Kind::Field, rect(0.0, 50.0, 100.0, 40.0)),
    ];
    s.nav.enter("play", C::Name);
    s.settle();
    s.nav.open_editing(P::Dialog, key(C::DialogField));
    s.settle();
    assert_eq!(s.ui.edits.take(), [(key(C::DialogField), String::new())]);
    assert!(s.told().editing);
    assert_eq!(s.nav.edit_began("Lan"), Did::Nothing);
    let typed = |text: &str, done| Did::Edit {
        key: key(C::DialogField),
        text: text.to_string(),
        done,
    };
    assert_eq!(s.nav.edited("Lann"), typed("Lann", false));
    assert_eq!(s.nav.end_edit(false), typed("Lan", true));
    s.nav.begin_edit(&s.ui, "x");
    assert_eq!(s.nav.edit_began("Lan"), typed("x", false));
    // A press on another control confirms it.
    s.nav.close(P::Dialog);
    assert!(!s.nav.editing());
}

/// The cursor glides from where it was, is at once where it wasn't showing, and hides for the pointer.
#[test]
fn the_cursor_glides_only_while_it_shows() {
    let mut s = Screen::new();
    let _keep = [
        s.add(C::Edit, Kind::Button, rect(0.0, 0.0, 100.0, 40.0)),
        s.add(C::Join, Kind::Button, rect(200.0, 0.0, 100.0, 40.0)),
    ];
    let start = web_time::Instant::now();
    let frame = |s: &mut Screen, ms| {
        s.nav.settle(&s.ui, Some(start + std::time::Duration::from_millis(ms)));
        let told = s.told();
        (told.shown, told.cursor.unwrap().x)
    };
    s.nav.enter("play", C::Edit);
    assert_eq!(frame(&mut s, 0), (false, 0.0));
    s.nav.used_keys(true);
    assert_eq!(frame(&mut s, 16), (true, 0.0));
    s.nav.go(&s.ui, Direction::Right);
    let (_, x) = frame(&mut s, 32);
    assert!(x > 0.0 && x < 200.0, "on its way: {x}");
    assert_eq!(frame(&mut s, 2000), (true, 200.0));
    s.nav.used_pointer();
    s.nav.go(&s.ui, Direction::Left);
    assert_eq!(frame(&mut s, 2016), (false, 0.0));
}

/// A page's controls scrolled out of its view are passed by from outside it, and reached from inside it.
#[test]
fn a_page_hides_what_is_scrolled_out_from_outside() {
    let screen = Screen::new();
    let r = screen.nav.registry();
    let _tokens = [
        Registry::register(&r, C::Settings, 0, Kind::Page),
        screen.add(C::SetName, Kind::Field, rect(516.0, 120.0, 320.0, 40.0)),
        screen.add(C::SetLast, Kind::Button, rect(516.0, 900.0, 160.0, 40.0)),
        screen.add(C::New, Kind::Button, rect(32.0, 88.0, 220.0, 44.0)),
    ];
    Registry::page(&r, C::Settings, rect(292.0, 88.0, 900.0, 600.0), 900.0, 0.0);
    let r = r.borrow();
    let ids = |from: C| -> Vec<C> {
        let near = r.candidates(None, Some(&key(from)), &|_| 0);
        let mut ids: Vec<C> = near.into_iter().map(|(k, _)| k.id).collect();
        ids.sort();
        ids
    };
    assert_eq!(ids(C::New), [C::SetName]);
    assert_eq!(ids(C::SetName), [C::New, C::SetLast]);
}

/// A list of cells in groups: the arrows go by lines and columns, over from one group to the next, a shorter line's last
/// cell taken where the column has none; and each cell is where the headings and the lines before it put it.
#[test]
fn a_grid_goes_by_lines_and_columns() {
    let grid = Grid::new(3, vec![0, 4, 5]);
    let line = |first, count, group, begins| GridLine {
        first,
        count,
        group,
        begins,
    };
    assert_eq!(
        grid.lines(9),
        [
            line(0, 3, 0, true),
            line(3, 1, 0, false),
            line(4, 1, 1, true),
            line(5, 3, 2, true),
            line(8, 1, 2, false)
        ]
    );
    for (i, l) in grid.lines(9).iter().enumerate() {
        for c in 0..l.count {
            assert_eq!(
                grid.cell(l.first + c),
                GridCell {
                    line: i as i32,
                    column: c,
                    group: l.group
                }
            );
        }
    }
    let go = |i, dir| grid.step(i, dir, 9);
    assert_eq!(
        (go(0, Direction::Left), go(0, Direction::Right), go(2, Direction::Right)),
        (None, Some(1), None)
    );
    assert_eq!(
        (go(2, Direction::Down), go(3, Direction::Down), go(4, Direction::Down)),
        (Some(3), Some(4), Some(5))
    );
    assert_eq!(
        (go(7, Direction::Up), go(0, Direction::Up), go(8, Direction::Down)),
        (Some(4), None, None)
    );

    let screen = Screen::new();
    let _list = screen.list(C::Builds, rect(10.0, 20.0, 400.0, 300.0), 9, 100.0, 0.0);
    let r = screen.nav.registry();
    Registry::grid(&r, C::Builds, 3, vec![0, 4, 5], 30.0, 90.0, 98.0);
    let r = r.borrow();
    assert_eq!(r.rect(&Key::new(C::Builds, 1)), Some(rect(108.0, 50.0, 90.0, 98.0)));
    assert_eq!(r.rect(&Key::new(C::Builds, 4)), Some(rect(10.0, 280.0, 90.0, 40.0)));
    assert_eq!(r.at((110.0, 60.0)), Some(Key::new(C::Builds, 1)));
    assert_eq!(r.at((110.0, 30.0)), None);
}
