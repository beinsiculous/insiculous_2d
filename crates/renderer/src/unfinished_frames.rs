//! How many frames the GPU has been given and has not finished.
//!
//! A browser takes every submission at once, however far behind the GPU is. Without a limit a slow
//! GPU's queue grows for as long as the page is open: the picture falls further behind the input,
//! and any other page's device request waits behind all of it. Natively, acquiring the surface
//! texture holds the loop to the display already.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// Frames the GPU may be behind before the next one is left out. One is the frame an ordinary GPU
/// is still drawing when the next begins, so a page that keeps up never reaches two.
const UNFINISHED_FRAME_LIMIT: u32 = 2;

/// Counts frames given to the GPU and not finished. Clones share the count.
#[derive(Clone, Debug, Default)]
pub struct UnfinishedFrames {
    count: Arc<AtomicU32>,
}

impl UnfinishedFrames {
    /// Whether the GPU is far enough behind that this frame should not be drawn. Asked before any
    /// of the frame's buffer writes, which would queue up as its submission would.
    pub fn at_limit(&self) -> bool {
        self.count.load(Ordering::Relaxed) >= UNFINISHED_FRAME_LIMIT
    }

    /// Count a frame just submitted. The answer is called once, when the GPU has finished it.
    /// Only the web counts: a native loop is held by its surface.
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn submitted(&self) -> impl FnOnce() + Send + 'static {
        self.count.fetch_add(1, Ordering::Relaxed);
        let count = self.count.clone();
        move || {
            count.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A GPU that keeps up has at most one frame unfinished when the next begins, and is never
    /// held back; one that falls two behind is left alone until it finishes one.
    #[test]
    fn test_frames_are_left_out_only_while_two_are_unfinished() {
        let frames = UnfinishedFrames::default();
        let first = frames.submitted();
        assert!(!frames.at_limit(), "one unfinished frame is the ordinary case");
        let second = frames.submitted();
        assert!(frames.at_limit());

        first();
        assert!(!frames.at_limit(), "a finished frame makes room for the next");
        second();
        assert!(!frames.at_limit());
    }

    /// However long the GPU takes, the queue holds no more than the limit.
    #[test]
    fn test_a_slow_gpu_never_has_more_than_the_limit_queued() {
        let frames = UnfinishedFrames::default();
        let mut queue = std::collections::VecDeque::new();
        let mut longest = 0;
        for tick in 0..100 {
            if !frames.at_limit() {
                queue.push_back(frames.submitted());
            }
            longest = longest.max(queue.len());
            // One frame finished for every three asked for.
            if tick % 3 == 0 {
                if let Some(finished) = queue.pop_front() {
                    finished();
                }
            }
        }
        assert_eq!(longest, 2);
    }
}
