//! A scroll that leaves the focus where it is, as the wheel does.

/// How far a view is scrolled by something other than the focus moving ([`crate::Nav::scroll`]): a pad's right
/// stick, or a key that means the view rather than the focus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scroll {
    /// So far at once, down positive, with no slide (the right stick, each frame it is tilted).
    By(f32),
    /// A page up (-1) or down (1): the view's height less a step, slid there.
    Page(i32),
    Top,
    Bottom,
}

impl Scroll {
    /// What a page leaves in view of the one before it, and the least a page moves.
    pub const STEP: f32 = 56.0;

    /// Where a view `view` tall, scrolled `at` of the `span` it can be, is scrolled to.
    pub fn to(self, at: f32, span: f32, view: f32) -> f32 {
        let to = match self {
            Scroll::By(by) => at + by,
            Scroll::Page(dir) => at + dir as f32 * (view - Self::STEP).max(Self::STEP),
            Scroll::Top => 0.0,
            Scroll::Bottom => span,
        };
        to.clamp(0.0, span.max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolls_go_by_pages_and_stop_at_the_ends() {
        assert_eq!(Scroll::Page(1).to(0.0, 1000.0, 300.0), 244.0);
        assert_eq!(Scroll::Page(-1).to(100.0, 1000.0, 300.0), 0.0);
        assert_eq!(Scroll::Page(1).to(0.0, 1000.0, 60.0), Scroll::STEP);
        assert_eq!(Scroll::Bottom.to(10.0, 1000.0, 300.0), 1000.0);
        assert_eq!(Scroll::By(-20.0).to(10.0, 1000.0, 300.0), 0.0);
    }
}
