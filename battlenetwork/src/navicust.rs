//! The NaviCust's page: the shapes of its programs, where they end on the board, and what the pointer does there.

use tayne::Rect;

/// A program's shape: a square of cells, row by row.
pub type Shape = Vec<Vec<bool>>;

/// A cell of a grid: its column and its row.
pub type Cell = (i32, i32);

/// `shape` turned a quarter clockwise `turns` times about its middle.
pub fn rotate(shape: &Shape, turns: u8) -> Shape {
    let n = shape.len();
    (0..turns % 4).fold(shape.clone(), |shape, _| {
        (0..n).map(|y| (0..n).map(|x| shape[n - 1 - x][y]).collect()).collect()
    })
}

/// The cells `shape` covers with its middle on (x, y).
pub fn cells(shape: &Shape, (x, y): Cell) -> Vec<Cell> {
    let middle = (shape.len() / 2) as i32;
    let rows = shape.iter().zip(y - middle..);
    rows.flat_map(|(row, y)| {
        row.iter()
            .zip(x - middle..)
            .filter(|(on, _)| **on)
            .map(move |(_, x)| (x, y))
    })
    .collect()
}

/// The smallest box round `shape`'s cells, row by row, and how many cells a row has (none: it has no cells).
pub fn boxed(shape: &Shape) -> (Vec<bool>, i32) {
    let cells = cells(shape, (0, 0));
    let columns = cells.iter().map(|c| c.0);
    let rows = cells.iter().map(|c| c.1);
    let (Some(left), Some(right)) = (columns.clone().min(), columns.max()) else {
        return (Vec::new(), 0);
    };
    let (top, bottom) = (rows.clone().min().unwrap_or(0), rows.max().unwrap_or(0));
    let has = (top..=bottom)
        .flat_map(|y| (left..=right).map(move |x| (x, y)))
        .map(|c| cells.contains(&c));
    (has.collect(), right - left + 1)
}

/// How a cell meets those round it: which of its sides are its piece's edge, and which of its corners' crossings are
/// within the piece (all four cells that meet there are the piece's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edges {
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
    pub left: bool,
    pub within_top_left: bool,
    pub within_top_right: bool,
    pub within_bottom_left: bool,
    pub within_bottom_right: bool,
}

/// The edges of the cell at (x, y), where `same` says whether another cell is the same piece's.
pub fn edges((x, y): Cell, same: impl Fn(Cell) -> bool) -> Edges {
    let on = |dx: i32, dy: i32| same((x + dx, y + dy));
    let within = |dx: i32, dy: i32| on(dx, 0) && on(0, dy) && on(dx, dy);
    Edges {
        top: !on(0, -1),
        right: !on(1, 0),
        bottom: !on(0, 1),
        left: !on(-1, 0),
        within_top_left: within(-1, -1),
        within_top_right: within(1, -1),
        within_bottom_left: within(-1, 1),
        within_bottom_right: within(1, 1),
    }
}

/// What the page's pointer areas tell, by `Nav.choose(Control.drag, …)`. A place is the window's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pointer {
    /// The left button down on a row of the programs.
    PressRow(i32),
    /// The left button down on the board.
    PressBoard((f32, f32)),
    /// The left button down off the board and the rows, with a piece in hand.
    PressOff((f32, f32)),
    /// The right button down on the board, or anywhere with a piece in hand.
    PressRight((f32, f32)),
    /// The pointer moved with a piece in hand and no button held, or the left button was let go.
    Over((f32, f32)),
    /// The wheel turned with a piece in hand.
    Wheel(i32),
}

impl Pointer {
    /// What `Nav.choose` said: the kind and the value `navicust.slint` gives.
    pub fn of(kind: i32, value: i32) -> Option<Pointer> {
        // (A place is one number there: x * 65536 + y.)
        let place = ((value.max(0) >> 16) as f32, (value.max(0) & 0xffff) as f32);
        Some(match kind {
            0 => Pointer::PressRow(value),
            1 => Pointer::PressBoard(place),
            3 | 7 => Pointer::Over(place),
            4 => Pointer::Wheel(value),
            8 => Pointer::PressRight(place),
            9 => Pointer::PressOff(place),
            _ => return None,
        })
    }

    /// Where the pointer is, in the window.
    pub fn place(self) -> Option<(f32, f32)> {
        match self {
            Pointer::PressBoard(at) | Pointer::PressOff(at) | Pointer::PressRight(at) | Pointer::Over(at) => Some(at),
            Pointer::PressRow(_) | Pointer::Wheel(_) => None,
        }
    }
}

/// The cell of a grid `side` cells a side under a point, from where the page laid its cells out (`rect`, by a cell's
/// index); none off the grid.
pub fn cell_under((x, y): (f32, f32), side: i32, rect: impl Fn(i32) -> Option<Rect>) -> Option<Cell> {
    // (Two cells side by side give the grid's pitch: a corner may be no cell.)
    let beside = (0..side * side).filter(|i| i % side + 1 < side);
    let (i, a, b) = beside.into_iter().find_map(|i| Some((i, rect(i)?, rect(i + 1)?)))?;
    let pitch = b.x - a.x;
    if pitch <= 0.0 {
        return None;
    }
    let at = |point: f32, cell: f32, index: i32| ((point - cell) / pitch).floor() as i32 + index;
    let cell = (at(x, a.x, i % side), at(y, a.y, i / side));
    ((0..side).contains(&cell.0) && (0..side).contains(&cell.1)).then_some(cell)
}

/// The wheel, which turns the piece in hand: a mouse's notch is a quarter, and a trackpad's small steps add up to one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel(i32);

impl Wheel {
    /// How far it goes for a quarter turn (a mouse's notch is more).
    const NOTCH: i32 = 40;

    /// It moved `by`: whether that turns the piece, and clockwise or back.
    pub fn turned(&mut self, by: i32) -> Option<bool> {
        self.0 += by;
        if self.0.abs() < Wheel::NOTCH {
            return None;
        }
        let clockwise = self.0 < 0;
        self.0 = 0;
        Some(clockwise)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An L: three cells down, and one to the right of the last.
    fn ell() -> Shape {
        ["010", "010", "011"]
            .iter()
            .map(|row| row.chars().map(|c| c == '1').collect())
            .collect()
    }

    #[test]
    fn a_shape_turns_clockwise_about_its_middle() {
        assert_eq!(cells(&ell(), (5, 5)), [(5, 4), (5, 5), (5, 6), (6, 6)]);
        assert_eq!(cells(&rotate(&ell(), 1), (5, 5)), [(4, 5), (5, 5), (6, 5), (4, 6)]);
        assert_eq!(rotate(&ell(), 4), ell());
        assert_eq!(boxed(&ell()), (vec![true, false, true, false, true, true], 2));
        assert_eq!(boxed(&vec![vec![false; 3]; 3]), (vec![], 0));
    }

    #[test]
    fn a_piece_ends_where_another_begins() {
        let square = [(0, 0), (1, 0), (0, 1), (1, 1)];
        let at = edges((0, 0), |c| square.contains(&c));
        assert!(at.top && at.left && !at.right && !at.bottom);
        assert!(at.within_bottom_right && !at.within_top_left && !at.within_top_right && !at.within_bottom_left);
    }

    #[test]
    fn a_point_is_over_the_cell_drawn_there() {
        // Three a side, 10 apart from (100, 50), with no cell at the corner.
        let rect = |i: i32| {
            (i != 0).then(|| Rect {
                x: 100.0 + (i % 3 * 10) as f32,
                y: 50.0 + (i / 3 * 10) as f32,
                w: 8.0,
                h: 8.0,
            })
        };
        assert_eq!(cell_under((101.0, 51.0), 3, rect), Some((0, 0)));
        assert_eq!(cell_under((125.0, 65.0), 3, rect), Some((2, 1)));
        assert_eq!(cell_under((131.0, 65.0), 3, rect), None);
        assert_eq!(cell_under((99.0, 65.0), 3, rect), None);
    }

    #[test]
    fn small_steps_of_the_wheel_add_up_to_a_turn() {
        let mut wheel = Wheel::default();
        assert_eq!((wheel.turned(-25), wheel.turned(-25)), (None, Some(true)));
        assert_eq!(wheel.turned(60), Some(false));
    }
}
