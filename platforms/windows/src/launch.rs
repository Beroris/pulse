//! Starting a program with the user's normal rights, also when Pulse itself runs as administrator.
//!
//! A program started the usual way gets the rights of the one that starts it. This one gets those of
//! the desktop, which are the ones the user's own clicks start programs with.

use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_ELEVATION_TYPE, TOKEN_QUERY,
    TokenElevationType, TokenElevationTypeFull, TokenPrimary,
};
use windows::Win32::System::Threading::{
    CREATE_PROCESS_LOGON_FLAGS, CREATE_UNICODE_ENVIRONMENT, CreateProcessWithTokenW, OpenProcess, OpenProcessToken, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
use windows::core::{PCWSTR, PWSTR};

use crate::util::{self, Owned, wide};

/// Starts `program` with normal rights. Returns its process ID, or `None` if it couldn't be, which
/// it also is when there's no desktop to take those rights from.
pub fn with_normal_rights(program: &Path, args: &[String]) -> Option<u32> {
    if !util::is_elevated() {
        return std::process::Command::new(program).args(args).spawn().ok().map(|c| c.id());
    }
    let token = desktop_token()?;
    let program_text = program.to_string_lossy();
    let mut line = wide(&std::iter::once(program_text.as_ref()).chain(args.iter().map(String::as_str)).map(crate::control::quote_arg).collect::<Vec<_>>().join(" "));
    let (app, folder) = (wide(&program_text), wide(&program.parent()?.to_string_lossy()));
    let startup = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut started = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessWithTokenW(
            token.get(),
            CREATE_PROCESS_LOGON_FLAGS(0),
            PCWSTR(app.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            CREATE_UNICODE_ENVIRONMENT,
            None,
            PCWSTR(folder.as_ptr()),
            &startup,
            &mut started,
        )
        .ok()?;
        let _ = CloseHandle(started.hThread);
        let _ = CloseHandle(started.hProcess);
    }
    Some(started.dwProcessId)
}

/// The rights the desktop runs with, for starting a program.
fn desktop_token() -> Option<Owned> {
    let mut pid = 0u32;
    unsafe {
        let desktop = GetShellWindow();
        if desktop.is_invalid() {
            return None;
        }
        GetWindowThreadProcessId(desktop, Some(&mut pid));
        let process = Owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut token = HANDLE::default();
        OpenProcessToken(process.get(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut token).ok()?;
        let token = Owned(token);
        // Someone started the desktop itself as administrator: those aren't normal rights. On an
        // account that has no others, with UAC off, it's another type and there's nothing to keep.
        let (mut kind, mut len) = (TOKEN_ELEVATION_TYPE::default(), 0u32);
        GetTokenInformation(token.get(), TokenElevationType, Some(&mut kind as *mut _ as *mut _), std::mem::size_of::<TOKEN_ELEVATION_TYPE>() as u32, &mut len).ok()?;
        if kind == TokenElevationTypeFull {
            return None;
        }
        let mut primary = HANDLE::default();
        let access = TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID;
        DuplicateTokenEx(token.get(), access, None, SecurityImpersonation, TokenPrimary, &mut primary).ok()?;
        Some(Owned(primary))
    }
}
