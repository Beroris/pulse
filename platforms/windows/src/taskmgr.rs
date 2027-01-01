//! Opening Pulse in place of Task Manager.
//!
//! When something starts taskmgr.exe, Windows starts the program in the `Debugger` value of
//! taskmgr.exe's Image File Execution Options key instead, with Task Manager's command line
//! after it. Process Explorer's "Replace Task Manager" works the same way. It catches every way
//! of opening Task Manager: Ctrl+Shift+Esc, the taskbar's menu, Ctrl+Alt+Del and `taskmgr`.
//! The key is under HKLM, so it applies to every account and only the elevated helper can
//! change it.
//!
//! It also applies whatever rights Task Manager is started with. So the helper keeps a copy of
//! Pulse in Program Files, the shared copy, and points Windows at that. All it does is hand over to
//! the copy the account uses, with normal rights ([`hand_over`]). It opens itself for an account
//! that hasn't set one.

use std::fs::File;
use std::io::{Read, Seek};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tm_core::platform::{ActionError, ActionResult, TaskManagerTarget};
use windows::Win32::Storage::FileSystem::{FILE_SHARE_READ, MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE};
use windows::Win32::UI::Shell::FOLDERID_ProgramFiles;
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows::core::PCWSTR;

use crate::util::{self, RegKey, wide};

const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe";
const VALUE: &str = "Debugger";
/// Under HKCU: the copy of Pulse the shared one opens for this account. The uninstaller reads and
/// clears it too.
const OPENS_KEY: &str = r"Software\Pulse";
const OPENS_VALUE: &str = "OpensForTaskManager";

/// The shared copy's folder under Program Files. The uninstaller knows it too.
const SHARED_FOLDER: &str = "Beroris Pulse";

fn shared_copy() -> Option<PathBuf> {
    util::known_folder(&FOLDERID_ProgramFiles).map(|f| f.join(SHARED_FOLDER).join("pulse.exe"))
}

/// Pulse's own exe, open since it started, while it runs as administrator.
static OWN_FILE: Mutex<Option<File>> = Mutex::new(None);

/// Opens Pulse's own exe, so that it stays the file that was started: nothing can change, move or
/// delete it meanwhile. For a Pulse that runs as administrator, which makes the shared copy from it.
pub fn hold_own_file() {
    let own = util::exe_path();
    if shared_copy().is_some_and(|s| same(&own, &s.to_string_lossy())) {
        return;
    }
    *OWN_FILE.lock().unwrap_or_else(|e| e.into_inner()) = File::options().read(true).share_mode(FILE_SHARE_READ.0).open(own).ok();
}

/// Lets go of it, for a portable update to take its place.
pub fn release_own_file() {
    *OWN_FILE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// What's in Pulse's own exe, if it has been held since the start.
fn own_contents() -> Option<Vec<u8>> {
    let mut held = OWN_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let file = held.as_mut()?;
    let mut contents = Vec::new();
    file.rewind().ok()?;
    file.read_to_end(&mut contents).ok()?;
    Some(contents)
}

/// Brings the shared copy up to date with this one, if it's this one it opens. Only works as
/// administrator, and does nothing otherwise.
pub fn refresh() {
    if target() != TaskManagerTarget::ThisApp {
        return;
    }
    if let (Some(own), Some(shared)) = (own_contents(), shared_copy()) {
        if std::fs::read(&shared).is_ok_and(|there| there != own) {
            let _ = put_copy(&own, &shared);
        }
    }
}

fn debugger() -> Option<String> {
    RegKey::open(HKEY_LOCAL_MACHINE, KEY, KEY_READ).and_then(|k| k.string(VALUE))
}

fn opens() -> Option<String> {
    RegKey::open(HKEY_CURRENT_USER, OPENS_KEY, KEY_READ).and_then(|k| k.string(OPENS_VALUE))
}

pub fn target() -> TaskManagerTarget {
    let shared = shared_copy().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    match classify(debugger().as_deref(), &util::exe_path(), &shared, opens().as_deref(), |p| Path::new(p).is_file()) {
        TaskManagerTarget::Other(path) if same(&path, &shared) => TaskManagerTarget::Other("another copy of Pulse".into()),
        TaskManagerTarget::Other(path) => {
            let name = crate::meta::version_info(&path).description.filter(|d| !d.trim().is_empty());
            TaskManagerTarget::Other(name.unwrap_or_else(|| file_name(&path).to_string()))
        }
        t => t,
    }
}

/// Points Task Manager at the shared copy, made from this one, or takes Pulse off it and removes
/// the shared copy. Off leaves another program's value alone. Neither asks for anything when there
/// is nothing to change. Which copy the shared one opens is [`open_this_copy`].
pub fn set(this_app: bool) -> ActionResult {
    let own = util::exe_path();
    let shared = shared_copy().ok_or_else(|| ActionError::Failed("Couldn't find the Program Files folder.".into()))?;
    if own.is_empty() {
        return Err(ActionError::Failed("Couldn't find Pulse's own file.".into()));
    }
    let shared_path = shared.to_string_lossy();
    let current = debugger();
    let points_at = |path: &str| current.as_deref().is_some_and(|c| same(program(c), path));
    if this_app {
        let is_shared = same(&own, &shared_path);
        if points_at(&shared_path) && (is_shared || matches!((std::fs::read(&own), std::fs::read(&shared)), (Ok(a), Ok(b)) if a == b)) {
            return Ok(());
        }
        // Before the copy, so that without administrator rights nothing is touched.
        let k = RegKey::create(HKEY_LOCAL_MACHINE, KEY).ok_or_else(refused)?;
        if !is_shared {
            let contents = own_contents().ok_or_else(|| ActionError::Failed("Couldn't read Pulse's own file. Close Pulse, open it again and try once more.".into()))?;
            put_copy(&contents, &shared).map_err(|e| ActionError::Failed(format!("Couldn't put a copy of Pulse in {}: {e}", shared.parent().unwrap_or(&shared).display())))?;
        }
        if !k.set_string(VALUE, &format!("\"{shared_path}\"")) {
            return Err(refused());
        }
    } else if points_at(&shared_path) || points_at(&own) {
        let k = RegKey::open(HKEY_LOCAL_MACHINE, KEY, KEY_READ | KEY_SET_VALUE).ok_or_else(refused)?;
        if !k.delete_value(VALUE) {
            return Err(refused());
        }
        remove_copy(&shared);
    }
    Ok(())
}

/// Has the shared copy open this one for this account, or no particular one. Without administrator
/// rights, so it's this account's choice and not that of whoever approved the change.
pub fn open_this_copy(this_app: bool) -> ActionResult {
    let own = util::exe_path();
    let is_shared = shared_copy().is_some_and(|s| same(&own, &s.to_string_lossy()));
    if this_app && !is_shared {
        let written = RegKey::create(HKEY_CURRENT_USER, OPENS_KEY).is_some_and(|k| k.set_string(OPENS_VALUE, &own));
        return if written { Ok(()) } else { Err(ActionError::Failed("Couldn't save which copy of Pulse to open.".into())) };
    }
    if let Some(k) = RegKey::open(HKEY_CURRENT_USER, OPENS_KEY, KEY_READ | KEY_SET_VALUE) {
        k.delete_value(OPENS_VALUE);
    }
    Ok(())
}

/// In the shared copy, when Windows started it in place of Task Manager: brings the running Pulse
/// forward, or starts this account's own copy with normal rights. `false` when this copy should
/// open itself: there's no other, or no desktop whose rights it could be started with.
pub fn hand_over(args: &[String]) -> bool {
    let own = util::exe_path();
    if !in_place_of_task_manager(args) || !shared_copy().is_some_and(|s| same(&own, &s.to_string_lossy())) {
        return false;
    }
    if crate::instance::running_pid().is_some() {
        let startup_page = args.iter().any(|a| a.eq_ignore_ascii_case("/startup"));
        return crate::instance::send(if startup_page { "startup" } else { "show" }, 0).is_some();
    }
    let Some(theirs) = opens().filter(|p| !same(p, &own) && Path::new(p).is_file()) else { return false };
    let Some(pid) = crate::launch::with_normal_rights(Path::new(&theirs), args) else { return false };
    unsafe {
        let _ = AllowSetForegroundWindow(pid);
    }
    true
}

/// Whether the command line is Task Manager's, as Windows passes it on. A command prompt leaves the
/// name as it was typed.
fn in_place_of_task_manager(args: &[String]) -> bool {
    args.first().is_some_and(|a| ["taskmgr.exe", "taskmgr"].iter().any(|name| file_name(a).eq_ignore_ascii_case(name)))
}

/// Writes the exe `contents` to `to`. The one there may be running, which lets it be renamed but not
/// replaced. If that fails, it stays.
fn put_copy(contents: &[u8], to: &Path) -> std::io::Result<()> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = to.with_extension("new");
    let written = std::fs::write(&new, contents);
    let old = match written.and_then(|_| to.exists().then(|| set_aside(to)).transpose()) {
        Ok(old) => old,
        Err(e) => {
            let _ = std::fs::remove_file(&new);
            return Err(e);
        }
    };
    // A virus scanner may have the new file open for a moment.
    let mut moved = std::fs::rename(&new, to);
    for _ in 0..20 {
        if moved.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        moved = std::fs::rename(&new, to);
    }
    if moved.is_err() {
        let _ = std::fs::remove_file(&new);
        if let Some(old) = &old {
            let _ = std::fs::rename(old, to);
        }
    } else if let Some(old) = &old {
        delete(old);
    }
    moved
}

/// Removes the shared copy and its folder, or has Windows do it at the next restart when it's
/// running.
fn remove_copy(shared: &Path) {
    if shared.exists() {
        if let Ok(old) = set_aside(shared) {
            delete(&old);
        }
    }
    if let Some(folder) = shared.parent() {
        // Only an empty one goes.
        if std::fs::remove_dir(folder).is_err() {
            delete_at_restart(folder);
        }
    }
}

/// Moves a file that may be running out of the way. Returns where it is now.
fn set_aside(file: &Path) -> std::io::Result<PathBuf> {
    let old = (0..100).map(|i| file.with_extension(format!("old{i}"))).find(|p| !p.exists() || std::fs::remove_file(p).is_ok()).ok_or(std::io::ErrorKind::AlreadyExists)?;
    std::fs::rename(file, &old)?;
    Ok(old)
}

/// Deletes a file as soon as Windows allows: now, or at the next restart when it's running.
fn delete(file: &Path) {
    if std::fs::remove_file(file).is_err() {
        delete_at_restart(file);
    }
}

fn delete_at_restart(path: &Path) {
    let p = wide(&path.to_string_lossy());
    unsafe {
        let _ = MoveFileExW(PCWSTR(p.as_ptr()), PCWSTR::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
    }
}

fn refused() -> ActionError {
    if util::is_elevated() {
        ActionError::Failed("Windows didn't allow the change.".into())
    } else {
        ActionError::NeedsElevation("Windows only lets administrators change what opens in place of Task Manager.".into())
    }
}

/// `shared` is where the shared copy goes, and `opens` the copy it opens for this account.
fn classify(command: Option<&str>, own: &str, shared: &str, opens: Option<&str>, exists: impl Fn(&str) -> bool) -> TaskManagerTarget {
    let program = command.map(program).unwrap_or("").trim();
    if program.is_empty() {
        TaskManagerTarget::TaskManager
    } else if program.contains(['\\', '/']) && !same(program, own) && !exists(program) {
        // A bare name is looked up on the PATH when it runs, so only a full path can be checked.
        TaskManagerTarget::Missing(program.to_string())
    } else if same(program, shared) && (same(own, shared) || opens.is_some_and(|o| same(o, own))) {
        TaskManagerTarget::ThisApp
    } else if same(program, own) {
        TaskManagerTarget::ThisAppDirectly
    } else {
        TaskManagerTarget::Other(program.to_string())
    }
}

/// Whether two paths are the same one, and not empty.
fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && a.to_lowercase() == b.to_lowercase()
}

/// The program a command line starts: its first argument, quoted or not.
fn program(command: &str) -> &str {
    let c = command.trim_start();
    match c.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(rest),
        None => c.split_whitespace().next().unwrap_or(""),
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use TaskManagerTarget::*;

    const OWN: &str = r"C:\Users\Me\AppData\Local\Programs\Pulse\pulse.exe";
    const SHARED: &str = r"C:\Program Files\Beroris Pulse\pulse.exe";

    fn check(command: Option<&str>) -> TaskManagerTarget {
        classify(command, OWN, SHARED, None, |p| p.to_lowercase().contains("procexp"))
    }

    #[test]
    fn reads_the_debugger_value() {
        assert_eq!(check(None), TaskManager);
        assert_eq!(check(Some("  ")), TaskManager);
        assert_eq!(check(Some(r#""C:\Users\Me\AppData\Local\Programs\Pulse\pulse.exe""#)), ThisAppDirectly, "as older versions set it up");
        assert_eq!(check(Some(r"c:\users\me\appdata\local\programs\pulse\PULSE.EXE")), ThisAppDirectly);
        assert_eq!(check(Some(r#""C:\Tools\procexp64.exe" /e"#)), Other(r"C:\Tools\procexp64.exe".into()));
        assert_eq!(check(Some(r#""D:\Old\Pulse-Portable.exe""#)), Missing(r"D:\Old\Pulse-Portable.exe".into()));
        assert_eq!(check(Some("ntsd -d")), Other("ntsd".into()));
    }

    #[test]
    fn knows_which_copy_the_shared_one_opens() {
        let command = format!("\"{SHARED}\"");
        let seen = |own: &str, opens: Option<&str>| classify(Some(&command), own, SHARED, opens, |_| true);
        assert_eq!(seen(OWN, Some(&OWN.to_uppercase())), ThisApp);
        assert_eq!(seen(OWN, Some(r"D:\Pulse-Portable.exe")), Other(SHARED.into()));
        assert_eq!(seen(OWN, None), Other(SHARED.into()), "set up by another account");
        assert_eq!(seen(SHARED, None), ThisApp, "the shared copy, opened as it is");
        assert_eq!(classify(Some(&command), OWN, SHARED, Some(OWN), |_| false), Missing(SHARED.into()));
    }

    #[test]
    fn the_copy_is_replaced_and_removed() {
        let dir = std::env::temp_dir().join(format!("pulse-shared-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let to = dir.join("Pulse").join("pulse.exe");
        for text in ["one", "two"] {
            put_copy(text.as_bytes(), &to).unwrap();
            assert_eq!(std::fs::read_to_string(&to).unwrap(), text);
            assert_eq!(std::fs::read_dir(to.parent().unwrap()).unwrap().count(), 1, "nothing left beside it");
        }
        // In use, so it can't be moved: the one there stays as it is.
        let held = File::options().read(true).share_mode(FILE_SHARE_READ.0).open(&to).unwrap();
        assert!(put_copy(b"three", &to).is_err());
        drop(held);
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "two");
        assert_eq!(std::fs::read_dir(to.parent().unwrap()).unwrap().count(), 1, "nothing left beside it");
        remove_copy(&to);
        assert!(!to.parent().unwrap().exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn knows_task_managers_command_line() {
        let is = |args: &[&str]| in_place_of_task_manager(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert!(is(&[r"C:\Windows\System32\Taskmgr.exe", "/4"]));
        assert!(is(&["taskmgr"]), "typed in a command prompt");
        assert!(!is(&[]) && !is(&["--background"]) && !is(&["--updated"]));
    }

    #[test]
    fn its_own_file_cannot_change_while_held() {
        assert!(own_contents().is_none());
        hold_own_file();
        let own = util::exe_path();
        assert!(own_contents().is_some_and(|c| c == std::fs::read(&own).unwrap()));
        assert!(std::fs::rename(&own, format!("{own}.moved")).is_err());
        release_own_file();
        assert!(own_contents().is_none());
    }
}
