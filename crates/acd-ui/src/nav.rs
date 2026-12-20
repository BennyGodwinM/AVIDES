//! Navigation history: which tab you came from, so Alt+Left and Alt+Right (or the mouse's back and
//! forward buttons) retrace your steps the way a browser does.

/// Most places kept.
const MAX: usize = 50;

#[derive(Debug, Clone, PartialEq)]
pub struct History<T: Copy + PartialEq> {
    back: Vec<T>,
    fwd: Vec<T>,
    cur: T,
    /// The next change of place is a back/forward move: it adds nothing to the history.
    moving: bool,
}

impl<T: Copy + PartialEq> History<T> {
    pub fn new(cur: T) -> Self {
        History {
            back: Vec::new(),
            fwd: Vec::new(),
            cur,
            moving: false,
        }
    }

    /// Call once a frame with the place the app is showing. A change that was not a back/forward move
    /// becomes a new step: the old place goes on the back list and the forward list is dropped.
    pub fn observe(&mut self, now: T) {
        if now == self.cur {
            return;
        }
        if self.moving {
            self.moving = false;
        } else {
            self.back.push(self.cur);
            if self.back.len() > MAX {
                self.back.remove(0);
            }
            self.fwd.clear();
        }
        self.cur = now;
    }

    /// The place to show for "back", if any. The caller then shows it and calls `observe` as usual.
    pub fn back(&mut self) -> Option<T> {
        let t = self.back.pop()?;
        self.fwd.push(self.cur);
        self.moving = true;
        Some(t)
    }

    pub fn forward(&mut self) -> Option<T> {
        let t = self.fwd.pop()?;
        self.back.push(self.cur);
        self.moving = true;
        Some(t)
    }

    #[cfg(test)]
    fn can_forward(&self) -> bool {
        !self.fwd.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_stack_back_forward() {
        // Visit Overview (1), Requirements (2), Report (3).
        let mut h = History::new(1);
        h.observe(2);
        h.observe(3);
        assert_eq!(h.back(), Some(2));
        h.observe(2);
        assert_eq!(h.back(), Some(1));
        h.observe(1);
        assert_eq!(h.back(), None);
        assert_eq!(h.forward(), Some(2));
        h.observe(2);
        assert_eq!(h.forward(), Some(3));
        h.observe(3);
        assert_eq!(h.forward(), None);
    }

    #[test]
    fn a_new_step_drops_the_forward_list() {
        let mut h = History::new(1);
        h.observe(2);
        h.back();
        h.observe(1);
        assert!(h.can_forward());
        h.observe(4);
        assert!(!h.can_forward());
        assert_eq!(h.back(), Some(1));
    }

    #[test]
    fn history_is_bounded() {
        let mut h = History::new(0u32);
        for i in 1..200 {
            h.observe(i);
        }
        let mut n = 0;
        while h.back().is_some() {
            n += 1;
        }
        assert_eq!(n, MAX);
    }
}
