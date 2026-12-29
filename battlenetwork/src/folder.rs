//! The folder's page: its lines, the library's groups, and how the library's cards are laid out.

use tayne::Grid;
pub use tayne::GridLine;

/// The most groups a library is shown in: names that begin with more letters than this (Chinese ones) are in none.
pub const MOST_GROUPS: usize = 60;

/// How many MB, and how much damage, the groups by those are; and the damage from which all are in one.
const MB_STEP: i32 = 10;
const DAMAGE_STEP: i32 = 50;
const MOST_DAMAGE: i32 = 300;

/// A line of the folder: a chip in a code, and the slots that hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line<T> {
    pub chip: T,
    pub slots: Vec<usize>,
}

/// A folder's slots gathered: a line for each chip in each code, in the order they first come.
pub fn gathered<T: PartialEq>(slots: impl IntoIterator<Item = Option<T>>) -> Vec<Line<T>> {
    let mut lines: Vec<Line<T>> = Vec::new();
    for (slot, chip) in slots.into_iter().enumerate() {
        let Some(chip) = chip else { continue };
        match lines.iter_mut().find(|line| line.chip == chip) {
            Some(line) => line.slots.push(slot),
            None => lines.push(Line {
                chip,
                slots: vec![slot],
            }),
        }
    }
    lines
}

/// The order of a folder's `size` slots that has its chips as `lines` has them: which slot each is to have what was in,
/// the empty ones last.
pub fn order<T>(lines: &[Line<T>], size: usize) -> Vec<usize> {
    let mut order: Vec<usize> = lines.iter().flat_map(|line| line.slots.iter().copied()).collect();
    let empty: Vec<usize> = (0..size).filter(|slot| !order.contains(slot)).collect();
    order.extend(empty);
    order
}

/// A group of the library's by a number or a letter: what tells it from the next, its heading, and what the rail that
/// jumps to it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub key: i32,
    pub title: String,
    pub short: String,
}

impl Group {
    fn new(key: i32, title: impl Into<String>, short: impl Into<String>) -> Group {
        Group {
            key,
            title: title.into(),
            short: short.into(),
        }
    }

    /// The names that begin with the letter `name` does, those that begin with none in one group.
    pub fn of_name(name: &str) -> Group {
        let letter = name.chars().next().filter(|c| c.is_alphabetic());
        let letter = letter.and_then(|c| c.to_uppercase().next()).unwrap_or('#');
        Group::of_letter(letter)
    }

    /// A code's, or a letter's.
    pub fn of_letter(letter: char) -> Group {
        Group::new(letter as i32, letter, letter)
    }

    pub fn of_megabytes(mb: i32) -> Group {
        let from = mb / MB_STEP * MB_STEP;
        Group::new(from, format!("{from}–{} MB", from + MB_STEP - 1), from.to_string())
    }

    pub fn of_damage(damage: i32) -> Group {
        match damage {
            ..=0 => Group::new(-1, "–", "–"),
            MOST_DAMAGE.. => {
                let most = format!("{MOST_DAMAGE}+");
                Group::new(MOST_DAMAGE, most.as_str(), most.as_str())
            }
            _ => {
                let from = damage / DAMAGE_STEP * DAMAGE_STEP;
                let first = from.max(1);
                Group::new(from, format!("{first}–{}", from + DAMAGE_STEP - 1), first.to_string())
            }
        }
    }
}

/// The lines `count` cards are laid out in (`FolderView.lines`).
pub fn lines(columns: i32, starts: Vec<i32>, count: i32) -> Vec<GridLine> {
    Grid::new(columns, starts).lines(count)
}

/// The group in view `down` the cards (`FolderView.group-at`), their lines `pitch` apart under headings `heading` tall.
pub fn group_at(columns: i32, starts: Vec<i32>, count: i32, down: f32, pitch: f32, heading: f32) -> i32 {
    let top = |above: usize, line: &GridLine| above as f32 * pitch + line.group as f32 * heading;
    let lines = lines(columns, starts, count).into_iter().enumerate();
    let above = lines.take_while(|(above, line)| top(*above, line) <= down + heading / 2.0);
    above.last().map_or(0, |(_, line)| line.group)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_gathered_in_the_order_its_chips_first_come() {
        let slots = [Some('b'), None, Some('a'), Some('b')];
        let lines = gathered(slots);
        let held: Vec<(char, &[usize])> = lines.iter().map(|l| (l.chip, &l.slots[..])).collect();
        assert_eq!(held, [('b', &[0, 3][..]), ('a', &[2][..])]);
        assert_eq!(order(&lines, 4), [0, 3, 2, 1]);
    }

    #[test]
    fn groups_begin_at_round_numbers() {
        let title = |group: Group| group.title;
        assert_eq!(title(Group::of_megabytes(7)), "0–9 MB");
        assert_eq!(title(Group::of_megabytes(20)), "20–29 MB");
        assert_eq!(title(Group::of_damage(0)), "–");
        assert_eq!(title(Group::of_damage(40)), "1–49");
        assert_eq!(title(Group::of_damage(50)), "50–99");
        assert_eq!(title(Group::of_damage(999)), "300+");
        assert_eq!(title(Group::of_name("cannon")), "C");
        assert_eq!(title(Group::of_name("+10")), "#");
    }

    #[test]
    fn the_group_in_view_is_the_last_whose_top_was_passed() {
        // Two groups, of three cards and of one, two to a line.
        let at = |down| group_at(2, vec![0, 3], 4, down, 100.0, 30.0);
        assert_eq!(at(0.0), 0);
        assert_eq!(at(150.0), 0);
        assert_eq!(at(230.0), 1);
    }
}
