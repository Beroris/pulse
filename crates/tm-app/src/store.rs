//! The settings file: reading it without losing what's in it, and writing it safely.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tm_core::settings::Settings;

/// What became of the settings file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Read in full, or there is none yet.
    Good,
    /// Something in it couldn't be made out. There's a copy of it at [`copy_path`].
    Kept,
    /// The same, but the copy couldn't be made: [`save`] has to set the file aside first.
    KeepFirst,
    /// It couldn't be opened, so what's in it isn't known. [`save`] leaves it alone.
    Locked,
}

/// Where a file that couldn't be read is kept.
pub fn copy_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

pub fn load(path: &Path) -> (Settings, State) {
    let bytes = match read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return (Settings::from_json("{}"), State::Good),
        Err(_) => return (Settings::from_json("{}"), State::Locked),
    };
    let (settings, whole) = Settings::read(&String::from_utf8_lossy(&bytes));
    let state = if whole {
        State::Good
    } else if std::fs::write(copy_path(path), &bytes).is_ok() {
        State::Kept
    } else {
        State::KeepFirst
    };
    (settings, state)
}

/// Reads the file, waiting a moment for a program that has it open, such as a backup.
fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 0;
    loop {
        match std::fs::read(path) {
            Err(e) if e.kind() != ErrorKind::NotFound && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            r => return r,
        }
    }
}

/// Writes the settings, unless that would lose what's in the file there.
pub fn save(path: &Path, text: &str, state: &mut State) -> std::io::Result<()> {
    if *state == State::Locked {
        return Ok(());
    }
    if *state == State::KeepFirst {
        match std::fs::rename(path, copy_path(path)) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => *state = State::Kept,
        }
    }
    write_atomic(path, text)
}

/// Writes a file so a crash or a power cut mid-write never leaves it half written: the new one is
/// on the disk before it takes the old one's place.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(text.as_bytes())?;
    // Some network and virtual drives can't do this, which is no reason not to save there.
    let _ = file.sync_all();
    drop(file);
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tm-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn atomic_write_replaces() {
        let dir = folder("write");
        let p = dir.join("settings.json");
        write_atomic(&p, "{\"a\":1}").unwrap();
        write_atomic(&p, "{\"a\":2}").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{\"a\":2}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_first_start_and_a_good_file_leave_nothing_behind() {
        let dir = folder("good");
        let p = dir.join("settings.json");
        assert!(load(&p) == (Settings::from_json("{}"), State::Good));
        std::fs::write(&p, r#"{"refresh_ms":2000}"#).unwrap();
        let (s, mut state) = load(&p);
        assert!(state == State::Good && s.refresh_ms == 2000);
        save(&p, &s.to_json(), &mut state).unwrap();
        assert!(!copy_path(&p).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_that_is_partly_unreadable_is_kept() {
        let dir = folder("partly");
        let p = dir.join("settings.json");
        let old = r#"{"theme":"sepia","refresh_ms":2000}"#;
        std::fs::write(&p, old).unwrap();
        let (s, mut state) = load(&p);
        assert!(state == State::Kept && s.refresh_ms == 2000);
        save(&p, &s.to_json(), &mut state).unwrap();
        assert_eq!(std::fs::read_to_string(copy_path(&p)).unwrap(), old);
        assert_eq!(load(&p).1, State::Good);
        // When no copy could be made, the file itself becomes the copy.
        std::fs::write(&p, old).unwrap();
        std::fs::remove_file(copy_path(&p)).unwrap();
        save(&p, "{}", &mut State::KeepFirst).unwrap();
        assert_eq!(std::fs::read_to_string(copy_path(&p)).unwrap(), old);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Another program holds the file and lets nobody else read it.
    #[test]
    #[cfg(windows)]
    fn a_file_in_use_is_never_overwritten() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = folder("in-use");
        let p = dir.join("settings.json");
        std::fs::write(&p, r#"{"refresh_ms":2000}"#).unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
        let (_, mut state) = load(&p);
        assert_eq!(state, State::Locked);
        drop(held);
        save(&p, "{}", &mut state).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), r#"{"refresh_ms":2000}"#);
        assert_eq!(load(&p).0.refresh_ms, 2000);
        let _ = std::fs::remove_dir_all(dir);
    }
}
