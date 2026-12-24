//! Notices when Windows has thrown away what a window shows, which the interface has to know to
//! draw all of it again (see `tm-app`'s `repaint.rs`). winit passes on every WM_PAINT as the same
//! "redraw" event, whether the app asked for a frame or Windows lost the contents, so a window's
//! messages are looked at before winit gets them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetUpdateRect, InvalidateRect};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{PBT_APMRESUMEAUTOMATIC, WM_ACTIVATE, WM_DISPLAYCHANGE, WM_NCDESTROY, WM_PAINT, WM_POWERBROADCAST};

const SUBCLASS_ID: usize = 1;

thread_local! {
    /// What to call for each watched window: the main window and the compact monitor.
    static LOST: RefCell<HashMap<isize, Rc<dyn Fn()>>> = RefCell::new(HashMap::new());
}

/// Calls `lost` before each frame in which the window's contents have to be drawn again. On the
/// window's own thread. A window that is already watched keeps the callback it has.
pub fn watch(window: HWND, lost: Box<dyn Fn()>) {
    let key = window.0 as isize;
    if LOST.with(|l| l.borrow().contains_key(&key)) {
        return;
    }
    if unsafe { SetWindowSubclass(window, Some(look), SUBCLASS_ID, 0).as_bool() } {
        LOST.with(|l| l.borrow_mut().insert(key, lost.into()));
        // For anything lost before now.
        repaint(window);
    }
}

unsafe extern "system" fn look(window: HWND, message: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    unsafe {
        match message {
            // A frame the app asked for comes with nothing to update (winit asks with
            // RDW_INTERNALPAINT). Anything else is Windows wanting lost contents back.
            WM_PAINT if GetUpdateRect(window, None, false).as_bool() => {
                let lost = LOST.with(|l| l.borrow().get(&(window.0 as isize)).cloned());
                if let Some(lost) = lost {
                    lost();
                }
            }
            // Times when the contents can go without Windows saying so: another screen mode, waking
            // from sleep. Coming to the front costs one frame and covers whatever is left.
            WM_DISPLAYCHANGE => repaint(window),
            WM_POWERBROADCAST if wp.0 as u32 == PBT_APMRESUMEAUTOMATIC => repaint(window),
            WM_ACTIVATE if wp.0 & 0xffff != 0 => repaint(window),
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(window, Some(look), SUBCLASS_ID);
                let gone = LOST.with(|l| l.borrow_mut().remove(&(window.0 as isize)));
                drop(gone);
            }
            _ => {}
        }
        DefSubclassProc(window, message, wp, lp)
    }
}

/// Has Windows send a WM_PAINT for the whole window.
fn repaint(window: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(window), None, false);
    }
}
