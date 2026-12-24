//! The player's keys and gamepads: which of their inputs press each of an app's buttons ([`Bindings`]), what is held
//! ([`Down`]), and a pad's directions as moves in the menus ([`Moves`]).
//!
//! The app reads the window's keys and polls anypad itself, and tells these what came.

use crate::{Direction, Held};
use anypad::{Axis, Button, Event, EventKind, Id};
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeMap};
use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;
use web_time::Instant;

/// How far a stick or a trigger is moved before it counts as held.
const PRESSED: f32 = 0.5;

/// How far it is moved before it is what the player means to bind.
const MEANT: f32 = 0.75;

/// One thing that presses a button.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Input {
    /// A key, by its place on the keyboard whatever its layout: the name the web's key events give it (`KeyZ`,
    /// `ArrowLeft`), as winit's `KeyCode` prints it.
    Key(String),
    #[serde(with = "ButtonName")]
    Button(Button),
    /// A stick leant one way, or a trigger.
    Axis {
        #[serde(with = "AxisName")]
        axis: Axis,
        dir: Dir,
    },
}

/// Which way an axis is moved. (A stick's down and right are positive, and a trigger's pull.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dir {
    Positive,
    Negative,
}

/// The buttons' names in the settings.
#[derive(Serialize, Deserialize)]
#[serde(remote = "Button", rename_all = "snake_case")]
enum ButtonName {
    South,
    East,
    West,
    North,
    #[serde(rename = "select")]
    Back,
    Start,
    #[serde(rename = "mode")]
    Guide,
    #[serde(rename = "left_thumb")]
    LeftStick,
    #[serde(rename = "right_thumb")]
    RightStick,
    LeftShoulder,
    RightShoulder,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
    Misc1,
    Misc2,
    Misc3,
    Misc4,
    Misc5,
    Misc6,
    RightPaddle1,
    LeftPaddle1,
    RightPaddle2,
    LeftPaddle2,
    Touchpad,
}

/// The axes' names in the settings.
#[derive(Serialize, Deserialize)]
#[serde(remote = "Axis")]
enum AxisName {
    #[serde(rename = "left_stick_x")]
    LeftX,
    #[serde(rename = "left_stick_y")]
    LeftY,
    #[serde(rename = "right_stick_x")]
    RightX,
    #[serde(rename = "right_stick_y")]
    RightY,
    #[serde(rename = "trigger_left")]
    LeftTrigger,
    #[serde(rename = "trigger_right")]
    RightTrigger,
}

impl Input {
    /// The key of this name.
    pub fn key(name: impl Into<String>) -> Input {
        Input::Key(name.into())
    }

    /// The left stick leant toward `dir`.
    pub fn left_stick(dir: Direction) -> Input {
        let (axis, dir) = match dir {
            Direction::Up => (Axis::LeftY, Dir::Negative),
            Direction::Down => (Axis::LeftY, Dir::Positive),
            Direction::Left => (Axis::LeftX, Dir::Negative),
            Direction::Right => (Axis::LeftX, Dir::Positive),
        };
        Input::Axis { axis, dir }
    }

    /// Whether it is a key, and not a pad's.
    pub fn is_key(&self) -> bool {
        matches!(self, Input::Key(_))
    }

    /// What the player means to bind by what they did with a pad, if it is something that can be bound.
    pub fn meant(event: &Event) -> Option<Input> {
        match event.kind {
            EventKind::Pressed(button) => Some(Input::Button(button)),
            EventKind::Moved(axis, value) if value.abs() > MEANT => Some(Input::Axis {
                axis,
                dir: if value > 0.0 { Dir::Positive } else { Dir::Negative },
            }),
            _ => None,
        }
    }
}

/// What is printed on a key, near enough, by its name: `KeyZ` is Z.
pub fn key_cap(name: &str) -> String {
    let cap = match name {
        "ArrowUp" => "↑",
        "ArrowDown" => "↓",
        "ArrowLeft" => "←",
        "ArrowRight" => "→",
        "Escape" => "Esc",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "Semicolon" => ";",
        "Quote" => "'",
        "BracketLeft" => "[",
        "BracketRight" => "]",
        "Backslash" | "IntlBackslash" => "\\",
        "Minus" => "-",
        "Equal" => "=",
        "Backquote" => "`",
        "PageUp" => "Page Up",
        "PageDown" => "Page Down",
        "CapsLock" => "Caps Lock",
        "ControlLeft" => "L Ctrl",
        "ControlRight" => "R Ctrl",
        "NumpadAdd" => "Num +",
        "NumpadSubtract" => "Num -",
        "NumpadMultiply" => "Num *",
        "NumpadDivide" => "Num /",
        "NumpadDecimal" => "Num .",
        _ => "",
    };
    if !cap.is_empty() {
        return cap.into();
    }
    for prefix in ["Key", "Digit"] {
        if let Some(rest) = name.strip_prefix(prefix).filter(|rest| rest.len() == 1) {
            return rest.into();
        }
    }
    if let Some(rest) = name.strip_prefix("Numpad").filter(|rest| !rest.is_empty()) {
        return format!("Num {rest}");
    }
    for (suffix, side) in [("Left", "L"), ("Right", "R")] {
        if let Some(rest) = name.strip_suffix(suffix).filter(|rest| !rest.is_empty()) {
            return format!("{side} {rest}");
        }
    }
    name.into()
}

/// An app's button, which the player binds.
pub trait Bound: Copy + PartialEq + 'static {
    /// All of them, in the order the settings show them.
    const ALL: &'static [Self];

    /// Its name in the settings.
    fn name(self) -> &'static str;

    /// What presses it until the player says otherwise.
    fn usual(self) -> Vec<Input>;
}

/// What presses each of an app's buttons `B`: any number of keys and pads' inputs each. One may press several buttons.
///
/// In the settings it is a map from the buttons' names to their inputs. A button that isn't in it has its usual ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings<B> {
    /// Of each of `B::ALL`, in its order.
    inputs: Vec<Vec<Input>>,
    of: PhantomData<B>,
}

impl<B: Bound> Default for Bindings<B> {
    fn default() -> Self {
        Bindings {
            inputs: B::ALL.iter().map(|button| button.usual()).collect(),
            of: PhantomData,
        }
    }
}

impl<B: Bound> Bindings<B> {
    /// What presses `button`.
    pub fn of(&self, button: B) -> &[Input] {
        &self.inputs[place(button)]
    }

    /// Have `input` press `button` too.
    pub fn add(&mut self, button: B, input: Input) {
        let inputs = &mut self.inputs[place(button)];
        if !inputs.contains(&input) {
            inputs.push(input);
        }
    }

    /// Have the `at`th of what presses `button` press it no more. Whether there was one.
    pub fn remove(&mut self, button: B, at: usize) -> bool {
        let inputs = &mut self.inputs[place(button)];
        let there = at < inputs.len();
        if there {
            inputs.remove(at);
        }
        there
    }

    /// The buttons `input` presses.
    pub fn pressed_by(&self, input: &Input) -> impl Iterator<Item = B> {
        self.pressed(move |of| of == input)
    }

    /// The buttons held.
    pub fn held(&self, down: &Down) -> impl Iterator<Item = B> {
        self.pressed(|input| down.has(input))
    }

    /// The buttons pressed by any input that `is` is true of.
    pub fn pressed(&self, is: impl Fn(&Input) -> bool) -> impl Iterator<Item = B> {
        let pressed = B::ALL.iter().zip(&self.inputs);
        pressed.filter_map(move |(button, inputs)| inputs.iter().any(&is).then_some(*button))
    }

    /// Whether `button` is held.
    pub fn is_held(&self, button: B, down: &Down) -> bool {
        self.of(button).iter().any(|input| down.has(input))
    }
}

fn place<B: Bound>(button: B) -> usize {
    let place = B::ALL.iter().position(|of| *of == button);
    place.expect("a button that is bound is one of them all")
}

impl<B: Bound> Serialize for Bindings<B> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut map = to.serialize_map(Some(B::ALL.len()))?;
        for (button, inputs) in B::ALL.iter().zip(&self.inputs) {
            map.serialize_entry(button.name(), inputs)?;
        }
        map.end()
    }
}

impl<'de, B: Bound> Deserialize<'de> for Bindings<B> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let mut kept = HashMap::<String, Vec<Input>>::deserialize(from)?;
        let inputs = B::ALL.iter();
        Ok(Bindings {
            inputs: inputs
                .map(|button| kept.remove(button.name()).unwrap_or_else(|| button.usual()))
                .collect(),
            of: PhantomData,
        })
    }
}

/// What is held now, of the keyboard and of each pad.
#[derive(Clone, Debug, Default)]
pub struct Down {
    keys: HashSet<String>,
    pads: HashMap<Id, Pad>,
}

#[derive(Clone, Debug, Default)]
struct Pad {
    buttons: HashSet<Button>,
    axes: HashMap<Axis, f32>,
}

impl Pad {
    fn has(&self, input: &Input) -> bool {
        match input {
            Input::Key(_) => false,
            Input::Button(button) => self.buttons.contains(button),
            Input::Axis { axis, dir } => {
                let at = self.axes.get(axis).copied().unwrap_or(0.0);
                match dir {
                    Dir::Positive => at > PRESSED,
                    Dir::Negative => at < -PRESSED,
                }
            }
        }
    }
}

impl Down {
    /// The key of this name was pressed, or let go.
    pub fn key(&mut self, name: impl Into<String>, pressed: bool) {
        let name = name.into();
        if pressed {
            self.keys.insert(name);
        } else {
            self.keys.remove(&name);
        }
    }

    /// What a pad did.
    pub fn pad(&mut self, event: &Event) {
        match event.kind {
            EventKind::Pressed(button) => {
                self.pads.entry(event.pad).or_default().buttons.insert(button);
            }
            EventKind::Released(button) => {
                self.pads.entry(event.pad).or_default().buttons.remove(&button);
            }
            EventKind::Moved(axis, value) => {
                self.pads.entry(event.pad).or_default().axes.insert(axis, value);
            }
            EventKind::Disconnected => {
                self.pads.remove(&event.pad);
            }
            _ => {}
        }
    }

    /// Nothing is held. (The window went to the back, or what listens is new.)
    pub fn clear(&mut self) {
        self.keys.clear();
        self.pads.clear();
    }

    /// Whether `input` is held, on any pad if it is a pad's.
    pub fn has(&self, input: &Input) -> bool {
        match input {
            Input::Key(name) => self.keys.contains(name),
            _ => self.pads.values().any(|pad| pad.has(input)),
        }
    }

    /// Whether the pad `on` holds `input`.
    pub fn pad_has(&self, on: Id, input: &Input) -> bool {
        self.pads.get(&on).is_some_and(|pad| pad.has(input))
    }

    /// Where an axis of the pad `on` is.
    pub fn axis(&self, on: Id, axis: Axis) -> f32 {
        let pad = self.pads.get(&on);
        pad.and_then(|pad| pad.axes.get(&axis)).copied().unwrap_or(0.0)
    }
}

/// The pads' directions as moves in the menus: the D-pad's and the left stick's, whatever is bound, repeated while
/// they are held as a key's are.
#[derive(Default)]
pub struct Moves {
    held: Held<Direction>,
    /// Whose the one held is.
    by: Option<By>,
    /// Where each pad's left stick is.
    sticks: HashMap<Id, (f32, f32)>,
}

#[derive(Clone, Copy, PartialEq)]
enum By {
    DPad(Id),
    Stick(Id),
}

impl Moves {
    /// What a pad did: the move it is, if it is one.
    pub fn event(&mut self, event: &Event, now: Instant) -> Option<Direction> {
        let pad = event.pad;
        match event.kind {
            EventKind::Pressed(button) => {
                let dir = direction(button)?;
                self.start(dir, By::DPad(pad), now);
                Some(dir)
            }
            EventKind::Released(button) => {
                if let Some(dir) = direction(button).filter(|_| self.by == Some(By::DPad(pad))) {
                    self.held.let_go(dir);
                }
                None
            }
            EventKind::Moved(axis, value) => {
                let at = self.sticks.entry(pad).or_default();
                match axis {
                    Axis::LeftX => at.0 = value,
                    Axis::LeftY => at.1 = value,
                    _ => return None,
                }
                let was = self.held.what().filter(|_| self.by == Some(By::Stick(pad)));
                let dir = leaning(*at, was.is_some());
                if dir.is_none() && was.is_some() {
                    self.stop();
                }
                let dir = dir.filter(|dir| was != Some(*dir))?;
                self.start(dir, By::Stick(pad), now);
                Some(dir)
            }
            EventKind::Disconnected => {
                self.sticks.remove(&pad);
                if [Some(By::DPad(pad)), Some(By::Stick(pad))].contains(&self.by) {
                    self.stop();
                }
                None
            }
            _ => None,
        }
    }

    /// The move held, if it repeats at `now`.
    pub fn due(&mut self, now: Instant) -> Option<Direction> {
        self.held.due(now)
    }

    /// The move held repeats no more.
    pub fn stop(&mut self) {
        self.held.stop();
        self.by = None;
    }

    fn start(&mut self, dir: Direction, by: By, now: Instant) {
        self.held.start(dir, now);
        self.by = Some(by);
    }
}

/// The D-pad's direction a button is.
pub fn direction(button: Button) -> Option<Direction> {
    match button {
        Button::DPadUp => Some(Direction::Up),
        Button::DPadDown => Some(Direction::Down),
        Button::DPadLeft => Some(Direction::Left),
        Button::DPadRight => Some(Direction::Right),
        _ => None,
    }
}

/// The one direction a stick leans in. It has to lean further to begin (`already` false) than to go on.
fn leaning((x, y): (f32, f32), already: bool) -> Option<Direction> {
    let enough = if already { 0.4 } else { 0.6 };
    if x.abs().max(y.abs()) < enough {
        return None;
    }
    Some(match (x.abs() > y.abs(), x > 0.0, y > 0.0) {
        (true, true, _) => Direction::Right,
        (true, false, _) => Direction::Left,
        (false, _, true) => Direction::Down,
        (false, _, false) => Direction::Up,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::held::DELAY;
    use serde_json::json;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Play {
        Up,
        Jump,
        Run,
    }

    impl Bound for Play {
        const ALL: &'static [Play] = &[Play::Up, Play::Jump, Play::Run];

        fn name(self) -> &'static str {
            match self {
                Play::Up => "up",
                Play::Jump => "jump",
                Play::Run => "run",
            }
        }

        fn usual(self) -> Vec<Input> {
            match self {
                Play::Up => vec![
                    Input::key("ArrowUp"),
                    Input::Button(Button::DPadUp),
                    Input::left_stick(Direction::Up),
                ],
                Play::Jump => vec![Input::key("KeyZ"), Input::Button(Button::South)],
                Play::Run => vec![],
            }
        }
    }

    const ONE: Id = Id(1);
    const TWO: Id = Id(2);

    fn did(pad: Id, kind: EventKind) -> Event {
        Event { pad, kind }
    }

    /// The settings are as Tango has always written them.
    #[test]
    fn bindings_are_kept_by_name() {
        let mut bindings = Bindings::<Play>::default();
        bindings.add(Play::Run, Input::Button(Button::Back));
        let kept = serde_json::to_value(&bindings).unwrap();
        let expected = json!({
            "up": [
                { "kind": "key", "value": "ArrowUp" },
                { "kind": "button", "value": "d_pad_up" },
                { "kind": "axis", "value": { "axis": "left_stick_y", "dir": "negative" } },
            ],
            "jump": [{ "kind": "key", "value": "KeyZ" }, { "kind": "button", "value": "south" }],
            "run": [{ "kind": "button", "value": "select" }],
        });
        assert_eq!(kept, expected);
        assert_eq!(serde_json::from_value::<Bindings<Play>>(kept).unwrap(), bindings);
    }

    #[test]
    fn a_button_the_settings_lack_has_its_usual_inputs() {
        let kept = json!({ "jump": [], "gone": [{ "kind": "key", "value": "KeyQ" }] });
        let bindings: Bindings<Play> = serde_json::from_value(kept).unwrap();
        assert_eq!(bindings.of(Play::Up), Play::Up.usual());
        assert_eq!(bindings.of(Play::Jump), []);
    }

    #[test]
    fn inputs_are_added_once_and_removed() {
        let mut bindings = Bindings::<Play>::default();
        let z = Input::key("KeyZ");
        bindings.add(Play::Jump, z.clone());
        assert_eq!(bindings.of(Play::Jump).len(), 2);
        // (One may press two buttons.)
        bindings.add(Play::Run, z.clone());
        assert_eq!(bindings.pressed_by(&z).collect::<Vec<_>>(), [Play::Jump, Play::Run]);
        assert!(bindings.remove(Play::Jump, 0));
        assert!(!bindings.remove(Play::Jump, 1));
        assert_eq!(bindings.of(Play::Jump), [Input::Button(Button::South)]);
    }

    /// A button is held until the last input that holds it is let go.
    #[test]
    fn a_button_is_held_by_any_of_its_inputs() {
        let bindings = Bindings::<Play>::default();
        let mut down = Down::default();
        down.key("ArrowUp", true);
        down.pad(&did(ONE, EventKind::Moved(Axis::LeftY, -0.9)));
        down.key("ArrowUp", false);
        assert_eq!(bindings.held(&down).collect::<Vec<_>>(), [Play::Up]);
        down.pad(&did(TWO, EventKind::Pressed(Button::South)));
        assert!(bindings.is_held(Play::Jump, &down));
        assert!(!down.pad_has(ONE, &Input::Button(Button::South)));
        down.pad(&did(TWO, EventKind::Disconnected));
        down.pad(&did(ONE, EventKind::Moved(Axis::LeftY, -0.3)));
        assert_eq!(bindings.held(&down).count(), 0);
    }

    #[test]
    fn a_stick_is_bound_once_it_is_moved_far() {
        let moved = |value| Input::meant(&did(ONE, EventKind::Moved(Axis::RightTrigger, value)));
        assert_eq!(moved(0.6), None);
        let pulled = Input::Axis {
            axis: Axis::RightTrigger,
            dir: Dir::Positive,
        };
        assert_eq!(moved(1.0), Some(pulled));
    }

    #[test]
    fn a_keys_cap_says_what_is_printed_on_it() {
        for (name, cap) in [
            ("KeyZ", "Z"),
            ("Digit1", "1"),
            ("ArrowUp", "↑"),
            ("ShiftLeft", "L Shift"),
            ("ControlRight", "R Ctrl"),
            ("Enter", "Enter"),
            ("NumpadEnter", "Num Enter"),
            ("Numpad4", "Num 4"),
            ("BracketLeft", "["),
            ("F5", "F5"),
        ] {
            assert_eq!(key_cap(name), cap);
        }
    }

    #[test]
    fn a_stick_leans_one_way_and_holds_it_a_little_longer() {
        assert_eq!(leaning((0.5, 0.1), false), None);
        assert_eq!(leaning((0.5, 0.1), true), Some(Direction::Right));
        assert_eq!(leaning((-0.9, 0.5), false), Some(Direction::Left));
        assert_eq!(leaning((0.2, 0.8), false), Some(Direction::Down));
        assert_eq!(leaning((0.2, -0.8), false), Some(Direction::Up));
    }

    /// A direction held repeats until it is let go, and another pad's stick at rest doesn't end it.
    #[test]
    fn a_pads_directions_move_and_repeat() {
        let start = Instant::now();
        let mut moves = Moves::default();
        let up = EventKind::Pressed(Button::DPadUp);
        assert_eq!(moves.event(&did(ONE, up), start), Some(Direction::Up));
        assert_eq!(moves.event(&did(TWO, EventKind::Moved(Axis::LeftX, 0.1)), start), None);
        assert_eq!(moves.due(start + DELAY), Some(Direction::Up));
        moves.event(&did(ONE, EventKind::Released(Button::DPadUp)), start);
        assert_eq!(moves.due(start + DELAY * 9), None);

        let right = EventKind::Moved(Axis::LeftX, 0.9);
        assert_eq!(moves.event(&did(TWO, right), start), Some(Direction::Right));
        assert_eq!(moves.event(&did(TWO, right), start), None, "it leans there already");
        moves.event(&did(TWO, EventKind::Disconnected), start);
        assert_eq!(moves.due(start + DELAY), None);
    }
}
