//! Frame-coalesced gesture writes, ported from
//! `src/renderer/helpers/frameWrite.js`.
//!
//! Touch input can deliver several moves per frame, so each move replaces
//! the pending write with one for its own position, and the next frame runs
//! the latest. Release and cancellation flush or drop it, so a settle
//! animation starts where the finger lifted and no stale write lands after
//! it.
//!
//! There is no `requestAnimationFrame` here: [`FrameWrite::schedule`]
//! reports whether the caller must request a frame, the caller feeds that
//! frame to [`FrameWrite::run_frame`], and [`FrameWrite::flush`] /
//! [`FrameWrite::cancel`] report whether a requested frame must be
//! cancelled.

#[derive(Default)]
pub struct FrameWrite {
    frame_requested: bool,
    pending: Option<Box<dyn FnMut()>>,
}

impl FrameWrite {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a frame is already requested and not yet run or cancelled.
    pub fn is_frame_requested(&self) -> bool {
        self.frame_requested
    }

    /// Replaces the pending write. Returns `true` when the caller must
    /// request the frame that will run it; further schedules before that
    /// frame coalesce into the same request.
    pub fn schedule(&mut self, write: impl FnMut() + 'static) -> bool {
        self.pending = Some(Box::new(write));
        if self.frame_requested {
            false
        } else {
            self.frame_requested = true;
            true
        }
    }

    /// The requested frame firing: runs the latest pending write, if any.
    pub fn run_frame(&mut self) {
        self.frame_requested = false;
        if let Some(mut write) = self.pending.take() {
            write();
        }
    }

    /// Runs the pending write now. Returns `true` when a requested frame
    /// must be cancelled so it cannot run a later write early.
    pub fn flush(&mut self) -> bool {
        let cancel_frame = self.frame_requested;
        self.run_frame();
        cancel_frame
    }

    /// Drops the pending write. Returns `true` when a requested frame must
    /// be cancelled.
    pub fn cancel(&mut self) -> bool {
        let cancel_frame = self.frame_requested;
        self.frame_requested = false;
        self.pending = None;
        cancel_frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn log() -> Rc<RefCell<Vec<&'static str>>> {
        Rc::new(RefCell::new(Vec::new()))
    }

    #[test]
    fn moves_coalesce_to_the_latest_write_per_frame() {
        let writes = log();
        let mut frame_write = FrameWrite::new();
        for name in ["first", "second", "latest"] {
            let writes = Rc::clone(&writes);
            let needs_frame = frame_write.schedule(move || writes.borrow_mut().push(name));
            assert_eq!(needs_frame, name == "first");
        }
        assert!(writes.borrow().is_empty());

        frame_write.run_frame();
        assert_eq!(*writes.borrow(), ["latest"]);
        assert!(!frame_write.is_frame_requested());

        // The next gesture requests a fresh frame.
        let writes2 = Rc::clone(&writes);
        assert!(frame_write.schedule(move || writes2.borrow_mut().push("next")));
        frame_write.run_frame();
        assert_eq!(*writes.borrow(), ["latest", "next"]);
    }

    #[test]
    fn flush_runs_now_and_cancel_drops() {
        let writes = log();
        let mut frame_write = FrameWrite::new();

        // Nothing pending and no frame requested: both are no-ops.
        assert!(!frame_write.flush());
        assert!(!frame_write.cancel());

        let flushed = Rc::clone(&writes);
        assert!(frame_write.schedule(move || flushed.borrow_mut().push("flushed")));
        assert!(frame_write.flush(), "the requested frame must be cancelled");
        assert_eq!(*writes.borrow(), ["flushed"]);
        assert!(!frame_write.is_frame_requested());

        let dropped = Rc::clone(&writes);
        assert!(frame_write.schedule(move || dropped.borrow_mut().push("dropped")));
        assert!(frame_write.cancel());
        frame_write.run_frame();
        assert_eq!(*writes.borrow(), ["flushed"]);
    }
}
