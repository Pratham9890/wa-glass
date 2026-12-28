//! Walks folders fast, and does work on many files on all cores while the
//! results still arrive in order.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, UNIX_EPOCH};

/// A file and what tells whether it has changed.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub path: PathBuf,
    pub size: u64,
    /// When it was changed, in milliseconds since 1970.
    pub changed: i64,
}

/// All files below `folder` whose lower case name `wanted` accepts, in the
/// order of their names. Folders and files that start with a dot are left out.
///
/// It takes size and time from the folder listing, which on Windows needs no
/// extra trip to the disk: 100,000 files take about a second. Run it in a
/// [`Job`](crate::jobs::Jobs) all the same.
///
/// # Errors
///
/// When the folder can't be opened, such as on an unplugged drive. Treat that
/// as "nothing is known", never as "all files are gone".
pub fn files(folder: &Path, wanted: &dyn Fn(&str) -> bool) -> std::io::Result<Vec<File>> {
    let mut out = Vec::new();
    walk(folder, wanted, &mut out)?;
    Ok(out)
}

/// The files this kit can show as pictures.
pub fn is_picture(name: &str) -> bool {
    [".png", ".jpg", ".jpeg"].iter().any(|e| name.ends_with(e))
}

fn walk(folder: &Path, wanted: &dyn Fn(&str) -> bool, out: &mut Vec<File>) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(folder)?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let Ok(m) = e.metadata() else { continue };
        if name.starts_with('.') {
            continue;
        }
        if m.is_dir() {
            let _ = walk(&e.path(), wanted, out);
        } else if wanted(&name) {
            let changed = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            out.push(File { path: e.path(), size: m.len(), changed: changed.map_or(0, |t| t.as_millis() as i64) });
        }
    }
    Ok(())
}

/// What is different from an earlier list: files that are new or changed, and
/// paths that are gone. Read only the first ones again, that is what makes a
/// second look at a large folder instant.
pub fn compare(before: &[File], now: &[File]) -> (Vec<File>, Vec<PathBuf>) {
    let old: HashMap<&Path, &File> = before.iter().map(|f| (f.path.as_path(), f)).collect();
    let new = now.iter().filter(|f| old.get(f.path.as_path()) != Some(f)).cloned().collect();
    let there: std::collections::HashSet<&Path> = now.iter().map(|f| f.path.as_path()).collect();
    let gone = before.iter().filter(|f| !there.contains(f.path.as_path())).map(|f| f.path.clone()).collect();
    (new, gone)
}

/// Calls `f` for every item on several threads and hands the results to `take`
/// in the order of the items, on the thread that called it. `take` returns
/// `false` to stop early. Results never pile up in memory.
pub fn in_order<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync, mut take: impl FnMut(usize, R) -> bool) {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get() / 2).clamp(1, 12).min(items.len());
    let (next, taken, stop) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicBool::new(false));
    std::thread::scope(|s| {
        let (tx, rx) = channel();
        for _ in 0..threads {
            let tx = tx.clone();
            let (f, next, taken, stop) = (&f, &next, &taken, &stop);
            s.spawn(move || {
                calm();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    // Not too far ahead, as results wait in memory.
                    while i > taken.load(Ordering::Acquire) + 64 && !stop.load(Ordering::Acquire) {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    let Some(item) = items.get(i) else { return };
                    if stop.load(Ordering::Acquire) || tx.send((i, f(item))).is_err() {
                        return;
                    }
                }
            });
        }
        drop(tx);
        let mut waiting = HashMap::new();
        let (mut at, mut on) = (0, true);
        for (i, r) in rx {
            waiting.insert(i, r);
            while on && let Some(r) = waiting.remove(&at) {
                on = take(at, r);
                at += 1;
                taken.store(at, Ordering::Release);
            }
            if !on {
                stop.store(true, Ordering::Release);
            }
        }
    });
}

/// Lets the window and everything else on the computer go before this thread.
pub fn calm() {
    use windows::Win32::System::Threading::*;
    // SAFETY: changes only the calling thread.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_compares_files() {
        let dir = std::env::temp_dir().join(format!("glass-kit-scan-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("in/.hidden")).unwrap();
        for f in ["b.png", "in/A.JPG", "in/x.txt", "in/.hidden/c.png"] {
            std::fs::write(dir.join(f), f).unwrap();
        }
        let a = files(&dir, &is_picture).unwrap();
        assert_eq!(a.iter().map(|f| f.path.file_name().unwrap().to_str().unwrap()).collect::<Vec<_>>(), ["b.png", "A.JPG"]);
        std::fs::remove_file(dir.join("b.png")).unwrap();
        std::fs::write(dir.join("in/new.png"), "x").unwrap();
        let (new, gone) = compare(&a, &files(&dir, &is_picture).unwrap());
        assert_eq!((new.len(), gone), (1, vec![dir.join("b.png")]));
        assert!(files(&dir.join("nowhere"), &is_picture).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn results_arrive_in_order() {
        let items: Vec<u64> = (0..500).collect();
        let mut got = Vec::new();
        in_order(&items, |i| {
            std::thread::sleep(Duration::from_micros((500 - i) % 7 * 50));
            i * 2
        }, |at, r| {
            got.push((at as u64, r));
            at < 400
        });
        assert_eq!(got.len(), 401);
        assert!(got.iter().all(|(a, r)| a * 2 == *r));
    }
}
