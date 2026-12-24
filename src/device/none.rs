//! Windows, Linux and a browser: nothing to hold.

pub struct Held;

impl Held {
    pub fn new(_why: &str) -> Held {
        Held
    }
}

pub fn tap() {}
