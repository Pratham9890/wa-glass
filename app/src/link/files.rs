//! Files on their way up and down, piece by piece: never whole in memory, and
//! the window hears how far they are.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::time::Instant;

use tokio::sync::oneshot;
use whatsapp_rust::download::Downloadable;
use whatsapp_rust::upload::UploadResponse;
use whatsapp_rust::wacore::download::DownloadWriter;
use whatsapp_rust::wacore::upload::{UploadSource, encrypt_media_streaming};

use super::*;

/// The window is told no more often than this.
const OFTEN: Duration = Duration::from_millis(80);
/// What a file is called until it is whole, and one that waits to go up.
const PART: &str = "part";
const SEALED: &str = "sealed";

/// Tells how much of a file has passed, between 0 and 1.
#[derive(Clone)]
struct Meter {
    tell: Teller,
    chat: PersonId,
    id: String,
    whole: u64,
    told: Option<Instant>,
}

impl Meter {
    fn at(&mut self, done: u64) {
        if self.whole == 0 || self.told.is_some_and(|t| t.elapsed() < OFTEN) {
            return;
        }
        self.told = Some(Instant::now());
        // 1 means that it is finished, which is told only when it is.
        let part = (done as f64 / self.whole as f64).clamp(0.0, 0.99) as f32;
        (self.tell)(News::Part { chat: self.chat.clone(), id: self.id.clone(), part });
    }
}

/// A file that tells how much of it was read or written.
struct Counted {
    file: File,
    done: u64,
    meter: Meter,
}

impl Read for Counted {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        let n = self.file.read(to)?;
        self.done += n as u64;
        self.meter.at(self.done);
        Ok(n)
    }
}

impl Write for Counted {
    fn write(&mut self, from: &[u8]) -> std::io::Result<usize> {
        let n = self.file.write(from)?;
        self.done += n as u64;
        self.meter.at(self.done);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

impl Seek for Counted {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        // Another try starts from the beginning.
        self.done = self.file.seek(to)?;
        Ok(self.done)
    }
}

impl DownloadWriter for Counted {
    fn truncate(&mut self, len: u64) -> std::io::Result<()> {
        DownloadWriter::truncate(&mut self.file, len)
    }
}

/// Files go up side by side, but a chat gets them one after the other.
#[derive(Default)]
pub struct Turns(Mutex<HashMap<PersonId, oneshot::Receiver<()>>>);

/// The place of one file. The next one's turn comes when this is dropped, also
/// when the file did not make it.
pub struct Turn {
    before: Option<oneshot::Receiver<()>>,
    _after: oneshot::Sender<()>,
}

impl Turns {
    pub fn take(&self, chat: &str) -> Turn {
        let (after, next) = oneshot::channel();
        Turn { before: self.0.lock().unwrap().insert(chat.into(), next), _after: after }
    }
}

impl Turn {
    pub async fn come(&mut self) {
        if let Some(b) = self.before.take() {
            let _ = b.await;
        }
    }
}

/// A file that is encrypted already. It goes away with this.
struct Sealed {
    path: PathBuf,
    size: u64,
    meter: Meter,
}

impl UploadSource for Sealed {
    fn len(&self) -> u64 {
        self.size
    }

    fn reader_from(&self, offset: u64) -> std::io::Result<Box<dyn Read + Send>> {
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(offset))?;
        // Many small reads of a disk are slow.
        Ok(Box::new(std::io::BufReader::with_capacity(64 * 1024, Counted { file, done: offset, meter: self.meter.clone() })))
    }
}

/// Removes a file when it is dropped, however things went.
struct Gone(PathBuf);

impl Drop for Gone {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// What was left when the app was closed in the middle of something.
pub fn sweep_halves(folder: &Path) {
    for e in std::fs::read_dir(media_folder(folder)).into_iter().flatten().flatten() {
        if e.path().extension().is_some_and(|x| x == PART || x == SEALED) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// `name` with another end behind its own.
fn beside(folder: &Path, name: &str, end: &str) -> PathBuf {
    folder.join(format!("{name}.{end}"))
}

/// Copies a file without holding up the connection.
pub async fn copy(from: &Path, to: &Path) -> bool {
    let (from, to) = (from.to_path_buf(), to.to_path_buf());
    tokio::task::spawn_blocking(move || {
        let done = std::fs::copy(&from, &to).is_ok();
        if !done {
            let _ = std::fs::remove_file(&to);
        }
        done
    })
    .await
    .unwrap_or(false)
}

impl Inner {
    fn meter(&self, chat: &str, id: &str, whole: u64) -> Meter {
        Meter { tell: self.tell.clone(), chat: chat.into(), id: id.into(), whole, told: None }
    }

    /// Encrypts a file onto the disk, then sends that up.
    pub async fn send_up(&self, client: &Client, chat: &str, id: &str, path: &Path, kind: MediaType) -> Option<UploadResponse> {
        let _slot = self.send_slots.acquire().await.ok()?;
        let folder = media_folder(&self.folder);
        let sealed = Gone(beside(&folder, &media_name(id, ""), SEALED));
        let (from, to) = (path.to_path_buf(), sealed.0.clone());
        let info = tokio::task::spawn_blocking(move || {
            let reader = std::io::BufReader::with_capacity(256 * 1024, File::open(from).ok()?);
            let mut writer = std::io::BufWriter::with_capacity(256 * 1024, File::create(to).ok()?);
            let info = encrypt_media_streaming(reader, &mut writer, kind).ok()?;
            writer.flush().ok()?;
            Some(info)
        })
        .await
        .ok()??;
        let size = std::fs::metadata(&sealed.0).ok()?.len();
        let source = Sealed { path: sealed.0.clone(), size, meter: self.meter(chat, id, size) };
        client.upload_stream(source, info, kind).await.ok()
    }

    /// Fetches what belongs to a message. A half of it never has the name of
    /// the whole one: the library checks it before this moves it there.
    pub async fn fetch_down(&self, client: &Client, chat: &str, id: &str, what: &dyn Downloadable, whole: u64, file: &Path) -> Result<(), ()> {
        let name = file.file_name().ok_or(())?.to_string_lossy();
        let part = beside(file.parent().ok_or(())?, &name, PART);
        let half = Gone(part.clone());
        let to = File::create(&part).map_err(|_| ())?;
        let to = Counted { file: to, done: 0, meter: self.meter(chat, id, whole) };
        // Closed before it moves.
        let mut to = client.download_to_writer(what, to, DownloadLimits::default()).await.map_err(|_| ())?;
        to.flush().map_err(|_| ())?;
        drop(to);
        std::fs::rename(&part, file).map_err(|_| ())?;
        drop(half);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard() -> (Meter, Arc<Mutex<Vec<f32>>>) {
        let all = Arc::new(Mutex::new(Vec::new()));
        let to = all.clone();
        let tell: Teller = Arc::new(move |n| {
            if let News::Part { part, .. } = n {
                to.lock().unwrap().push(part);
            }
            true
        });
        (Meter { tell, chat: "a".into(), id: "b".into(), whole: 1000, told: None }, all)
    }

    #[test]
    fn a_file_tells_how_far_it_is_and_never_that_it_is_finished() {
        let dir = std::env::temp_dir().join(format!("wa-glass-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a");
        std::fs::write(&path, [7; 1000]).unwrap();
        let (meter, all) = heard();
        let mut c = Counted { file: File::open(&path).unwrap(), done: 0, meter };
        let mut to = [0; 500];
        c.read_exact(&mut to).unwrap();
        // The second half comes too soon to be told.
        c.read_exact(&mut to).unwrap();
        c.meter.told = None;
        c.meter.at(c.done);
        assert_eq!(*all.lock().unwrap(), [0.5, 0.99]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn files_of_a_chat_keep_their_order() {
        let turns = Turns::default();
        let (first, mut second, mut other) = (turns.take("a"), turns.take("a"), turns.take("b"));
        let ready = |t: &mut Turn| {
            let mut c = std::pin::pin!(t.come());
            c.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())).is_ready()
        };
        assert!(ready(&mut other), "another chat waits for nobody");
        let mut third = turns.take("a");
        // The first one did not make it: that holds nobody up.
        drop(first);
        assert!(ready(&mut second));
        assert!(!ready(&mut third));
        drop(second);
    }

    #[test]
    fn an_upload_that_goes_on_counts_from_there_and_halves_are_swept() {
        let dir = std::env::temp_dir().join(format!("wa-glass-sealed-{}", std::process::id()));
        let media = media_folder(&dir);
        std::fs::create_dir_all(&media).unwrap();
        let (whole, half, sealed) = (media.join("a.jpg"), media.join("b.jpg.part"), media.join("c.bin.sealed"));
        for f in [&whole, &half, &sealed] {
            std::fs::write(f, (0..1000).map(|n| n as u8).collect::<Vec<_>>()).unwrap();
        }
        let (meter, all) = heard();
        let s = Sealed { path: sealed.clone(), size: 1000, meter };
        let mut rest = Vec::new();
        s.reader_from(900).unwrap().read_to_end(&mut rest).unwrap();
        assert_eq!(rest, (900..1000).map(|n| n as u8).collect::<Vec<_>>());
        // Not from nothing again.
        assert!(all.lock().unwrap()[0] > 0.9);
        sweep_halves(&dir);
        assert_eq!([&whole, &half, &sealed].map(|f| f.exists()), [true, false, false]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
