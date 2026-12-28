//! A controls page (`ui/bindings.slint`): what each of its cells shows of the player's bindings, and asking for one to
//! add. A cell is a row's keys, or its pad's inputs. A row binds one of the app's buttons, or the four ways: `ways`,
//! which are up, down, left and right in that order.

use crate::Direction;
use crate::input::{Bindings, Bound, Dir, Input};
use anypad::{Axis, Button};

/// What a pad's input is drawn as (`PadIcon`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Face,
    Dpad,
    Stick,
    StickPress,
    Shoulder,
    Trigger,
    Start,
    Select,
    Home,
    Other,
}

/// How a pad's input is drawn (`PadInput`): which way, 0 up, 1 right, 2 down, 3 left, or -1 all of them; and its letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub icon: Icon,
    pub way: i32,
    pub text: &'static str,
}

/// How an input is drawn; none: it is a key.
pub fn drawn(input: &Input) -> Option<Drawn> {
    let of = |icon, way, text| Some(Drawn { icon, way, text });
    let side = |left| if left { "L" } else { "R" };
    match input {
        Input::Key(_) => None,
        Input::Button(button) => match button {
            Button::North => of(Icon::Face, 0, ""),
            Button::East => of(Icon::Face, 1, ""),
            Button::South => of(Icon::Face, 2, ""),
            Button::West => of(Icon::Face, 3, ""),
            Button::DPadUp => of(Icon::Dpad, 0, ""),
            Button::DPadRight => of(Icon::Dpad, 1, ""),
            Button::DPadDown => of(Icon::Dpad, 2, ""),
            Button::DPadLeft => of(Icon::Dpad, 3, ""),
            Button::LeftShoulder | Button::RightShoulder => {
                of(Icon::Shoulder, -1, side(*button == Button::LeftShoulder))
            }
            Button::LeftStick | Button::RightStick => of(Icon::StickPress, -1, side(*button == Button::LeftStick)),
            Button::Start => of(Icon::Start, -1, ""),
            Button::Back => of(Icon::Select, -1, ""),
            Button::Guide => of(Icon::Home, -1, ""),
            Button::LeftPaddle1 => of(Icon::Other, -1, "P1"),
            Button::RightPaddle1 => of(Icon::Other, -1, "P2"),
            Button::LeftPaddle2 => of(Icon::Other, -1, "P3"),
            Button::RightPaddle2 => of(Icon::Other, -1, "P4"),
            Button::Misc1 => of(Icon::Other, -1, "M1"),
            Button::Misc2 => of(Icon::Other, -1, "M2"),
            Button::Misc3 => of(Icon::Other, -1, "M3"),
            Button::Misc4 => of(Icon::Other, -1, "M4"),
            Button::Misc5 => of(Icon::Other, -1, "M5"),
            Button::Misc6 => of(Icon::Other, -1, "M6"),
            Button::Touchpad => of(Icon::Other, -1, "TP"),
        },
        Input::Axis { axis, dir } => {
            let plus = *dir == Dir::Positive;
            match axis {
                Axis::LeftX | Axis::RightX => of(Icon::Stick, if plus { 1 } else { 3 }, side(*axis == Axis::LeftX)),
                Axis::LeftY | Axis::RightY => of(Icon::Stick, if plus { 2 } else { 0 }, side(*axis == Axis::LeftY)),
                Axis::LeftTrigger => of(Icon::Trigger, -1, "L2"),
                Axis::RightTrigger => of(Icon::Trigger, -1, "R2"),
            }
        }
    }
}

/// What has all four ways as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whole {
    Dpad,
    LeftStick,
    RightStick,
}

impl Whole {
    const ALL: [Whole; 3] = [Whole::Dpad, Whole::LeftStick, Whole::RightStick];

    /// Its inputs, in the ways' order.
    fn inputs(self) -> [Input; 4] {
        let dirs = [Direction::Up, Direction::Down, Direction::Left, Direction::Right];
        match self {
            Whole::Dpad => [Button::DPadUp, Button::DPadDown, Button::DPadLeft, Button::DPadRight].map(Input::Button),
            Whole::LeftStick => dirs.map(Input::left_stick),
            Whole::RightStick => dirs.map(|dir| match Input::left_stick(dir) {
                Input::Axis { axis: Axis::LeftX, dir } => Input::Axis {
                    axis: Axis::RightX,
                    dir,
                },
                Input::Axis { dir, .. } => Input::Axis {
                    axis: Axis::RightY,
                    dir,
                },
                other => other,
            }),
        }
    }
}

/// One thing a cell shows, and takes away as one: an input and the button it presses, or all four ways of a D-pad or a
/// stick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown<B> {
    pub inputs: Vec<(B, Input)>,
    pub whole: Option<Whole>,
}

impl<B: Bound> Shown<B> {
    /// The input it is, or a whole one's first.
    pub fn input(&self) -> &Input {
        &self.inputs[0].1
    }

    /// How it is drawn: a whole one without a way. None: it is a key.
    pub fn drawn(&self) -> Option<Drawn> {
        let one = drawn(self.input())?;
        Some(if self.whole.is_some() {
            Drawn { way: -1, ..one }
        } else {
            one
        })
    }

    /// Have it press what it does no more.
    pub fn remove(&self, from: &mut Bindings<B>) {
        for (button, input) in &self.inputs {
            if let Some(at) = from.of(*button).iter().position(|of| of == input) {
                from.remove(*button, at);
            }
        }
    }
}

/// What the cell of the pads' inputs (`pads`), or of the keys, shows in the row that binds `buttons`.
pub fn shown<B: Bound>(bindings: &Bindings<B>, buttons: &[B], pads: bool) -> Vec<Shown<B>> {
    let mut inputs: Vec<(B, Input)> = Vec::new();
    for &button in buttons {
        let of = bindings.of(button).iter().filter(|input| input.is_key() != pads);
        inputs.extend(of.map(|input| (button, input.clone())));
    }
    let mut out = Vec::new();
    if buttons.len() == 4 {
        for whole in Whole::ALL {
            let all: Vec<_> = buttons.iter().copied().zip(whole.inputs()).collect();
            if all.iter().all(|one| inputs.contains(one)) {
                inputs.retain(|one| !all.contains(one));
                out.push(Shown {
                    inputs: all,
                    whole: Some(whole),
                });
            }
        }
    }
    out.extend(inputs.into_iter().map(|one| Shown {
        inputs: vec![one],
        whole: None,
    }));
    out
}

/// A cell asks for a key, or a pad's input, to add. The ways are asked for in turn, unless a D-pad or a stick says them
/// all.
#[derive(Clone, Debug)]
pub struct Asking<B> {
    buttons: Vec<B>,
    pads: bool,
    ways: Vec<Input>,
}

/// What came of an input while a cell asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer<B> {
    /// It is the other device's, or can't be bound: the cell asks no more.
    Stop,
    /// It is one of the ways: the next is asked for.
    Next,
    /// It is the last way's own, held on: nothing changes.
    Same,
    /// These are to be bound, and the cell asks no more.
    Bind(Vec<(B, Input)>),
}

impl<B: Bound> Asking<B> {
    pub fn new(buttons: &[B], pads: bool) -> Self {
        Asking {
            buttons: buttons.to_vec(),
            pads,
            ways: Vec::new(),
        }
    }

    /// Which of the ways it asks for; none: it asks for one thing alone.
    pub fn way(&self) -> Option<usize> {
        (self.buttons.len() == 4).then_some(self.ways.len())
    }

    /// The player's next input.
    pub fn answer(&mut self, input: Input) -> Answer<B> {
        if input.is_key() == self.pads {
            return Answer::Stop;
        }
        if self.way().is_none() {
            return Answer::Bind(self.buttons.iter().map(|&button| (button, input.clone())).collect());
        }
        let whole = Whole::ALL
            .into_iter()
            .map(Whole::inputs)
            .find(|all| all.contains(&input));
        if let Some(all) = whole.filter(|_| self.ways.is_empty()) {
            return Answer::Bind(self.buttons.iter().copied().zip(all).collect());
        }
        if self.ways.contains(&input) {
            return Answer::Same;
        }
        self.ways.push(input);
        if self.ways.len() < self.buttons.len() {
            return Answer::Next;
        }
        Answer::Bind(self.buttons.iter().copied().zip(self.ways.drain(..)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Play {
        Up,
        Down,
        Left,
        Right,
        Jump,
    }

    const WAYS: [Play; 4] = [Play::Up, Play::Down, Play::Left, Play::Right];

    impl Bound for Play {
        const ALL: &'static [Play] = &[Play::Up, Play::Down, Play::Left, Play::Right, Play::Jump];

        fn name(self) -> &'static str {
            ["up", "down", "left", "right", "jump"][self as usize]
        }

        fn usual(self) -> Vec<Input> {
            let Some(at) = WAYS.iter().position(|way| *way == self) else {
                return vec![Input::key("KeyZ"), Input::Button(Button::South)];
            };
            let keys = ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"];
            vec![
                Input::key(keys[at]),
                Whole::Dpad.inputs()[at].clone(),
                Whole::LeftStick.inputs()[at].clone(),
            ]
        }
    }

    /// A pad's four ways are one thing, until one of them is gone.
    #[test]
    fn a_whole_pad_is_one() {
        let mut b = Bindings::<Play>::default();
        assert_eq!(shown(&b, &WAYS, false).len(), 4);
        let pads = shown(&b, &WAYS, true);
        assert_eq!(
            pads.iter().map(|one| one.whole).collect::<Vec<_>>(),
            [Some(Whole::Dpad), Some(Whole::LeftStick)]
        );
        assert_eq!(pads[0].drawn().map(|d| (d.icon, d.way)), Some((Icon::Dpad, -1)));
        b.remove(Play::Up, 1);
        assert_eq!(
            shown(&b, &WAYS, true).len(),
            4,
            "the stick, and three ways of the D-pad"
        );
        pads[1].remove(&mut b);
        assert_eq!(shown(&b, &WAYS, true).len(), 3);
        assert_eq!(
            shown(&b, &[Play::Jump], true)[0].drawn().map(|d| (d.icon, d.way)),
            Some((Icon::Face, 2))
        );
        assert_eq!(shown(&b, &[Play::Jump], false)[0].drawn(), None);
    }

    /// The ways are asked for in turn, or a pad says them all; the other device's input stops it.
    #[test]
    fn the_ways_are_asked_for_in_turn() {
        let mut ask = Asking::new(&WAYS, false);
        for (at, key) in ["KeyI", "KeyK", "KeyJ"].into_iter().enumerate() {
            assert_eq!(ask.way(), Some(at));
            assert_eq!(ask.answer(Input::key(key)), Answer::Next);
            assert_eq!(ask.answer(Input::key(key)), Answer::Same);
        }
        let Answer::Bind(all) = ask.answer(Input::key("KeyL")) else {
            panic!("the last")
        };
        assert_eq!(all[2], (Play::Left, Input::key("KeyJ")));
        assert_eq!(all[3], (Play::Right, Input::key("KeyL")));

        let mut ask = Asking::new(&WAYS, true);
        assert_eq!(ask.answer(Input::key("KeyI")), Answer::Stop);
        let Answer::Bind(all) = ask.answer(Input::Button(Button::DPadLeft)) else {
            panic!("all")
        };
        assert_eq!(all[0], (Play::Up, Input::Button(Button::DPadUp)));

        let mut ask = Asking::new(&[Play::Jump], false);
        assert_eq!(
            (ask.way(), ask.answer(Input::Button(Button::East))),
            (None, Answer::Stop)
        );
        assert_eq!(
            ask.answer(Input::key("Space")),
            Answer::Bind(vec![(Play::Jump, Input::key("Space"))])
        );
    }
}
