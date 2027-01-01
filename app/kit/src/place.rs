//! Where the app keeps its data. Usually that is a folder of Windows for this
//! user. With a file called [`MARKER`] beside the exe the app is portable:
//! everything it writes itself is in [`DATA`] beside the exe, whatever folder
//! it was started from. A portable app that can't write there does not start.
//! It never uses the folder of Windows instead.

use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The file beside the exe that makes the app portable.
pub const MARKER: &str = "portable.marker";
/// The folder beside the exe with all the data of a portable app.
pub const DATA: &str = "Data";

static PORTABLE: AtomicBool = AtomicBool::new(false);
static TRIAL: AtomicBool = AtomicBool::new(false);

/// This is the first start after an update, and it is not sure yet that the new
/// version works. Nothing that can't be taken back may happen until then, such
/// as talking to a server.
pub fn trial() -> bool {
    TRIAL.load(Ordering::SeqCst)
}

pub fn set_trial(on: bool) {
    TRIAL.store(on, Ordering::SeqCst);
}

/// The app keeps everything beside its exe. Known once the app starts.
pub fn portable() -> bool {
    PORTABLE.load(Ordering::Relaxed)
}

/// Where the app `name` keeps its data, if it is not portable.
pub fn folder(name: &str) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join(name)
}

/// Finds the folder with the data. Call it first in `main`, while there is only
/// one thread: a portable app also moves its temporary files.
pub(crate) fn settle(name: &str) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("Windows does not say where this app is: {e}"))?;
    let Some(data) = beside(&exe)? else { return Ok(folder(name)) };
    let temp = ready(&data)?;
    // SAFETY: no other thread runs yet that could read them at the same time.
    unsafe {
        std::env::set_var("TMP", &temp);
        std::env::set_var("TEMP", &temp);
    }
    // Windows takes another folder without a word if it doesn't like this one.
    let chosen = std::env::temp_dir();
    if chosen != temp && !matches!((chosen.canonicalize(), temp.canonicalize()), (Ok(a), Ok(b)) if a == b) {
        return Err(cant(&data, "the path is too long for Windows"));
    }
    PORTABLE.store(true, Ordering::Relaxed);
    Ok(data)
}

/// The data folder beside this exe, if the marker is there.
fn beside(exe: &Path) -> Result<Option<PathBuf>, String> {
    let home = exe.parent().ok_or("This app is in no folder")?;
    match home.join(MARKER).try_exists() {
        Ok(there) => Ok(there.then(|| home.join(DATA))),
        Err(e) => Err(format!("Can't see whether this app is portable: {e}")),
    }
}

/// Makes the folder and one for temporary files, and tries to write there.
fn ready(data: &Path) -> Result<PathBuf, String> {
    let temp = data.join("temp");
    std::fs::create_dir_all(&temp).map_err(|e| cant(data, e))?;
    for dir in [data, &temp] {
        let probe = dir.join(format!("write-test-{}", std::process::id()));
        std::fs::write(&probe, "x").and_then(|()| std::fs::remove_file(&probe)).map_err(|e| cant(data, e))?;
    }
    Ok(temp)
}

fn cant(data: &Path, why: impl std::fmt::Display) -> String {
    format!(
        "This portable app keeps all its data in\n{}\nand can't write there: {why}\n\nMove the whole folder of the app to a place where you can write, such as Documents or a USB drive. Nothing was saved anywhere else.",
        data.display()
    )
}

/// Takes the data for this app alone, as long as the returned file is open.
/// `None`: another one has it, perhaps for another user or on another computer.
pub(crate) fn take(data: &Path) -> Result<Option<File>, String> {
    const SHARING_VIOLATION: i32 = 32;
    match OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(data.join("in-use.lock")) {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) => Ok(None),
        Err(e) if e.kind() == ErrorKind::PermissionDenied => Err(cant(data, "Windows does not allow it")),
        Err(e) => Err(cant(data, e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("glass-kit place {}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_the_marker_makes_it_portable() {
        let home = new("marker");
        let exe = home.join("app.exe");
        assert_eq!(beside(&exe), Ok(None));
        // A folder that happens to be there changes nothing.
        std::fs::create_dir(home.join(DATA)).unwrap();
        assert_eq!(beside(&exe), Ok(None));
        std::fs::write(home.join(MARKER), "").unwrap();
        assert_eq!(beside(&exe), Ok(Some(home.join(DATA))));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn it_makes_its_folders_and_leaves_no_test_file() {
        let data = new("ready").join(DATA);
        let temp = ready(&data).unwrap();
        assert_eq!(temp, data.join("temp"));
        assert_eq!(std::fs::read_dir(&data).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);
        std::fs::remove_dir_all(data.parent().unwrap()).unwrap();
    }

    #[test]
    fn it_says_so_when_it_cant_write() {
        let home = new("blocked");
        let data = home.join(DATA);
        std::fs::write(&data, "not a folder").unwrap();
        let said = ready(&data).unwrap_err();
        assert!(said.contains(&*data.to_string_lossy()));
        assert_eq!(std::fs::read_to_string(&data).unwrap(), "not a folder");
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn one_app_at_a_time_has_the_data() {
        let data = new("taken");
        let first = take(&data).unwrap();
        assert!(first.is_some());
        assert!(take(&data).unwrap().is_none());
        drop(first);
        assert!(take(&data).unwrap().is_some());
        std::fs::remove_dir_all(data).unwrap();
    }
}
