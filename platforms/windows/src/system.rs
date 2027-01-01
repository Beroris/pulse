//! Windows' own DLLs, always from Windows' own folder and never from beside Pulse or from the
//! folder it was started in, which for the portable copy may be full of downloads. There are three
//! ways in, and each needs its own answer:
//!
//! - DLLs the program names: `build.rs` passes `/DEPENDENTLOADFLAG:0x800` to the linker. They load
//!   before `main`, so nothing in here could do it. A few bring in others from anywhere,
//!   so they're loaded when first used.
//! - DLLs that Windows itself loads later, by name, on Pulse's behalf: `only_system_dlls`, the
//!   first thing `main` does.
//! - DLLs loaded by hand: `load_library`.
//!
//! `scripts/test-dlls-windows.ps1` checks the finished program's first seconds. Common Controls
//! comes from Windows' side-by-side store instead, as the manifest asks.

use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_LIBRARY_SEARCH_USER_DIRS, LoadLibraryExW, SetDefaultDllDirectories};
use windows::core::{PCWSTR, w};

/// Loads a DLL that comes with Windows.
pub fn load_library(name: PCWSTR) -> windows::core::Result<HMODULE> {
    unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
}

/// From here on, a DLL asked for by name alone comes from Windows' folder. Other programs' add-ons,
/// which reading an icon can bring in, are asked for by their full path, and so still find the DLLs
/// they're linked to beside them.
pub fn only_system_dlls() {
    unsafe {
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS);
    }
    // Windows' drawing functions act differently once this is loaded, and the check for a graphics
    // driver calls them first. Without it, Pulse set to draw with the GPU crashes where there's none.
    let _ = load_library(w!("opengl32.dll"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::LoadLibraryW;

    /// The linker writes what `build.rs` asked for into the program, at this place in its load
    /// configuration.
    #[test]
    #[cfg(all(target_env = "msvc", target_pointer_width = "64"))]
    fn dlls_the_program_names_come_from_the_system_folder() {
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        unsafe {
            let base = GetModuleHandleW(None).unwrap().0 as *const u8;
            let long = |at: usize| (base.add(at) as *const u32).read_unaligned() as usize;
            // The optional header starts 24 bytes past the signature. Its eleventh directory is this one.
            let config = long(long(0x3C) + 24 + 112 + 10 * 8);
            assert!(config != 0 && long(config) >= 80, "no load configuration");
            assert_eq!((base.add(config + 78) as *const u16).read_unaligned() as u32, LOAD_LIBRARY_SEARCH_SYSTEM32.0);
        }
    }

    #[test]
    fn a_dll_that_is_not_part_of_windows_is_not_found() {
        assert!(load_library(w!("uxtheme.dll")).is_ok());
        // Beside the running program, where Windows would otherwise look first.
        let beside = std::env::current_exe().unwrap().with_file_name("pulse-test-planted.dll");
        std::fs::copy(format!(r"{}System32\version.dll", crate::util::windows_dir()), &beside).unwrap();
        let found = load_library(w!("pulse-test-planted.dll")).is_ok();
        // Asked for as Windows' own code does, without saying where from.
        only_system_dlls();
        let found_by_name = unsafe { LoadLibraryW(w!("pulse-test-planted.dll")) }.is_ok();
        let path = crate::util::wide(&beside.to_string_lossy());
        let by_path = unsafe { LoadLibraryW(PCWSTR(path.as_ptr())) };
        let found_by_path = by_path.is_ok();
        if let Ok(library) = by_path {
            let _ = unsafe { FreeLibrary(library) };
        }
        let _ = std::fs::remove_file(&beside);
        assert!(!found && !found_by_name && found_by_path);
    }
}
