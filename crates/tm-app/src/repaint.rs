//! Drawing a whole window again.
//!
//! Slint's software renderer draws only what changed since the last frame and copies only that to
//! the window. When the system throws the window's contents away nothing in Pulse has changed, so
//! it would copy nothing: the window stays blank, and parts come back only as they change.

use i_slint_core::lengths::{LogicalPoint, LogicalRect, LogicalSize};
use i_slint_core::window::WindowInner;

/// Makes the next frame a whole one. Doesn't ask for that frame.
pub fn whole_next_frame(window: &slint::Window) {
    let size = window.size().to_logical(window.scale_factor());
    // A pixel over, so rounding at a fractional scale can't leave an edge out. The renderer cuts it
    // to the window.
    let all = LogicalRect::new(LogicalPoint::default(), LogicalSize::new(size.width + 1.0, size.height + 1.0));
    WindowInner::from_pub(window).window_adapter().renderer().mark_dirty_region(all.into());
}
