//! Sticker packs: the ones people send, and the ones behind an address. Each
//! is a folder with its stickers and a small file that says what it is.

use super::*;
use crate::model::Pack;
use whatsapp_rust::download::Downloadable as _;

/// WhatsApp packs have at most this many, and none is larger.
const MOST: usize = 60;
const LARGEST: usize = 2_000_000;

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct About {
    id: String,
    name: String,
    by: String,
    /// When it came here.
    time: i64,
}

/// Only letters and digits, so a name somebody sent never leaves the folder.
fn safe(id: &str) -> String {
    let clean: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).take(80).collect();
    if clean.is_empty() { "pack".into() } else { clean }
}

/// The name of a pack in "https://wa.me/stickerpack/name".
pub fn pack_in(address: &str) -> Option<String> {
    let rest = address.trim();
    let rest = rest.strip_prefix("https://").or(rest.strip_prefix("http://")).unwrap_or(rest);
    let rest = rest.strip_prefix("wa.me/stickerpack/").or(rest.strip_prefix("api.whatsapp.com/stickerpack/"))?;
    let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    (!id.is_empty()).then_some(id)
}

/// The files in a zip, by name. Only what a sticker pack needs of it.
fn unzip(data: &[u8]) -> Option<HashMap<String, Vec<u8>>> {
    use std::io::Read as _;
    let two = |at: usize| Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?) as usize);
    let four = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
    // Its list is at the end, below a remark of at most 64 kB.
    let end = (0..=data.len().checked_sub(22)?).rev().take(66_000).find(|i| data[*i..].starts_with(b"PK\x05\x06"))?;
    let (count, mut at) = (two(end + 10)?, four(end + 16)?);
    let mut out = HashMap::new();
    for _ in 0..count.min(MOST * 2 + 4) {
        if !data.get(at..)?.starts_with(b"PK\x01\x02") {
            return None;
        }
        let (how, packed, whole) = (two(at + 10)?, four(at + 20)?, four(at + 24)?);
        let (name, more, remark, from) = (two(at + 28)?, two(at + 30)?, two(at + 32)?, four(at + 42)?);
        let called = String::from_utf8_lossy(data.get(at + 46..at + 46 + name)?).into_owned();
        at += 46 + name + more + remark;
        if whole > LARGEST {
            continue;
        }
        let start = from + 30 + two(from + 26)? + two(from + 28)?;
        let body = data.get(start..start.checked_add(packed)?)?;
        let bytes = match how {
            0 => body.to_vec(),
            8 => {
                let mut b = Vec::new();
                flate2::read::DeflateDecoder::new(body).take(LARGEST as u64).read_to_end(&mut b).ok()?;
                b
            }
            _ => continue,
        };
        out.insert(called, bytes);
    }
    Some(out)
}

fn webp(b: &[u8]) -> bool {
    b.len() > 16 && b.len() <= LARGEST && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP"
}

/// Whether a WebP has several pictures.
fn moves(b: &[u8]) -> bool {
    &b[12..16] == b"VP8X" && b.get(20).is_some_and(|f| f & 2 != 0)
}

/// All packs in this folder, the newest first.
pub fn read_packs(folder: &Path) -> Vec<Pack> {
    let mut all: Vec<(i64, Pack)> = Vec::new();
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let Some(a) = std::fs::read(e.path().join("pack.json")).ok().and_then(|d| serde_json::from_slice::<About>(&d).ok()) else { continue };
        let mut files: Vec<PathBuf> = std::fs::read_dir(e.path()).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|x| x == "webp")).collect();
        files.sort();
        let key = safe(&a.id);
        let stickers = files.into_iter().enumerate().map(|(n, file)| sticker(&format!("pack {key} {n}"), file)).collect();
        all.push((a.time, Pack { id: a.id, name: a.name, by: a.by, stickers }));
    }
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    all.into_iter().map(|a| a.1).collect()
}

/// One sticker of a pack as if somebody had sent it, so everything that shows
/// and sends stickers can take it.
fn sticker(id: &str, file: PathBuf) -> Message {
    use std::io::Read as _;
    let mut head = [0u8; 32];
    let _ = std::fs::File::open(&file).and_then(|mut f| f.read_exact(&mut head));
    let size = std::fs::metadata(&file).map_or(0, |m| m.len());
    Message {
        id: id.into(),
        kind: Kind::Sticker,
        more: More::Sticker { moves: moves(&head), lottie: false },
        media: Some(Media { mime: "image/webp".into(), size, width: 512, height: 512, preview: Vec::new(), file: Some(file) }),
        ..Default::default()
    }
}

/// Writes a pack. A half written one never looks like a whole one.
fn write_pack(folder: &Path, about: &About, stickers: &[Vec<u8>]) -> Result<(), String> {
    let good: Vec<&Vec<u8>> = stickers.iter().filter(|s| webp(s)).take(MOST).collect();
    if good.is_empty() {
        return Err("This app can't show the stickers of this pack".into());
    }
    let wrong = |_| "The stickers can't be written on this PC".to_string();
    let to = folder.join(safe(&about.id));
    std::fs::create_dir_all(&to).map_err(wrong)?;
    // Under other names first: if the disk is full, the old pack is still whole.
    let new = |n: usize| to.join(format!("{n:02}.new"));
    for (n, s) in good.iter().enumerate() {
        if let Err(e) = std::fs::write(new(n), s) {
            for n in 0..=n {
                let _ = std::fs::remove_file(new(n));
            }
            return Err(wrong(e));
        }
    }
    // A pack that came again is smaller sometimes: the old stickers go, or
    // ones that are no longer in it would still show.
    for old in std::fs::read_dir(&to).into_iter().flatten().flatten() {
        let path = old.path();
        if path.extension().is_some_and(|x| x == "webp") {
            let _ = std::fs::remove_file(path);
        }
    }
    for n in 0..good.len() {
        std::fs::rename(new(n), to.join(format!("{n:02}.webp"))).map_err(wrong)?;
    }
    std::fs::write(to.join("pack.json"), serde_json::to_vec(about).unwrap_or_default()).map_err(wrong)
}

impl Inner {
    fn packs_folder(&self) -> PathBuf {
        self.folder.join("packs")
    }

    pub(super) fn packs(&self) {
        self.say(News::Packs(read_packs(&self.packs_folder())));
    }

    /// Takes a pack off this PC. Stickers that were sent stay in their chats.
    pub(super) fn drop_pack(&self, id: &str) {
        let _ = std::fs::remove_dir_all(self.packs_folder().join(safe(id)));
        self.packs();
    }

    /// The pack in a message.
    pub(super) async fn pack_from(&self, chat: PersonId, id: String) {
        let done = self.pack_of(&chat, &id).await;
        self.pack_done(done);
    }

    /// The pack behind an address.
    pub(super) async fn pack_at(self: &Arc<Self>, id: String) {
        let done = self.pack_there(&id).await;
        self.pack_done(done);
    }

    fn pack_done(&self, done: Result<String, String>) {
        if done.is_ok() {
            self.packs();
        }
        self.say(News::PackCame(done));
    }

    async fn pack_of(&self, chat: &str, id: &str) -> Result<String, String> {
        let client = tokio::time::timeout(Duration::from_secs(20), self.ready()).await.ok().flatten().ok_or("There is no connection right now")?;
        let gone = "This sticker pack is no longer available";
        let m = self.store.message(chat, id).ok().flatten().ok_or(gone)?;
        let whole = wa::Message::decode_from_slice(&m.raw).map_err(|_| gone)?;
        let p = extra::inside(&whole).sticker_pack_message.as_option().ok_or(gone)?;
        let empty = Vec::new();
        let params = DownloadParams::encrypted(
            p.direct_path.clone().ok_or(gone)?,
            p.media_key.as_deref().ok_or(gone)?,
            p.file_sha256.as_deref().unwrap_or(&empty),
            p.file_enc_sha256.as_deref().unwrap_or(&empty),
            p.file_length.unwrap_or(0),
            MediaType::StickerPack,
        )
        .map_err(|_| gone)?;
        let bytes = client.download(&params, DownloadLimits::default()).await.map_err(|_| gone)?;
        let mut files = unzip(&bytes).ok_or("This sticker pack can't be read")?;
        let stickers: Vec<Vec<u8>> = p.stickers.iter().filter_map(|s| files.remove(s.file_name.as_deref()?)).collect();
        let about = About {
            id: p.sticker_pack_id.clone().unwrap_or_else(|| id.into()),
            name: p.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "Stickers".into()),
            by: p.publisher.clone().unwrap_or_default(),
            time: now(),
        };
        write_pack(&self.packs_folder(), &about, &stickers)?;
        Ok(about.name)
    }

    async fn pack_there(self: &Arc<Self>, id: &str) -> Result<String, String> {
        let client = tokio::time::timeout(Duration::from_secs(20), self.ready()).await.ok().flatten().ok_or("There is no connection right now")?;
        let pack = client.fetch_sticker_pack(id, "en").await.map_err(|_| "No sticker pack found for this link")?;
        // A few at a time, in their order.
        let mut stickers = Vec::new();
        let items: Vec<_> = pack.stickers.into_iter().take(MOST).collect();
        let mut missing = 0;
        for part in items.chunks(6) {
            let jobs: Vec<_> = part
                .iter()
                .cloned()
                .map(|s| {
                    let client = client.clone();
                    threads().spawn(async move {
                        s.direct_path()?;
                        client.download(&s, DownloadLimits::default()).await.ok()
                    })
                })
                .collect();
            for j in jobs {
                match j.await.ok().flatten() {
                    Some(s) => stickers.push(s),
                    None => missing += 1,
                }
            }
        }
        let about = About { id: id.into(), name: pack.name.filter(|n| !n.is_empty()).unwrap_or_else(|| "Stickers".into()), by: pack.publisher.unwrap_or_default(), time: now() };
        write_pack(&self.packs_folder(), &about, &stickers)?;
        // Half a pack is said, not shown as if it were whole.
        if missing > 0 && !stickers.is_empty() {
            let what = if missing == 1 { "1 sticker of this pack couldn't be downloaded".to_string() } else { format!("{missing} stickers of this pack couldn't be downloaded") };
            self.say(News::Problem(what));
        }
        Ok(about.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(moving: bool) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
        b.push(if moving { 2 } else { 0 });
        b.extend([0; 20]);
        b
    }

    #[test]
    fn a_pack_is_unpacked_kept_and_dropped() {
        use whatsapp_rust::wacore::sticker_pack::{StickerInput, create_sticker_pack_zip};
        let (a, b) = (picture(false), picture(true));
        let zip = create_sticker_pack_zip("lake", &[StickerInput::new(&a), StickerInput::new(&b)], &a).unwrap();
        let mut files = unzip(&zip.zip_bytes).unwrap();
        let stickers: Vec<_> = zip.stickers.iter().filter_map(|s| files.remove(s.file_name.as_deref()?)).collect();
        assert_eq!(stickers, [a.clone(), b]);
        let dir = std::env::temp_dir().join(format!("wa-glass-packs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // A name that wants out of the folder stays in it.
        let about = About { id: "../../lake".into(), name: "By the lake".into(), by: "Maya".into(), time: 5 };
        write_pack(&dir, &about, &stickers).unwrap();
        let all = read_packs(&dir);
        assert_eq!((all.len(), all[0].name.as_str(), all[0].stickers.len()), (1, "By the lake", 2));
        assert!(all[0].stickers[0].media.as_ref().unwrap().file.as_ref().unwrap().starts_with(dir.join("lake")));
        assert_eq!(all[0].stickers[1].more, More::Sticker { moves: true, lottie: false });
        assert!(write_pack(&dir, &about, &[b"no picture at all, really".to_vec()]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_zips_and_addresses() {
        assert!(unzip(b"").is_none() && unzip(&[0; 100]).is_none());
        let mut bad = vec![0; 22];
        bad[..4].copy_from_slice(b"PK\x05\x06");
        bad[10] = 9;
        bad[16] = 200;
        assert!(unzip(&bad).is_none());
        assert_eq!(pack_in("https://wa.me/stickerpack/Lake_1?x=2").as_deref(), Some("Lake_1"));
        assert_eq!(pack_in("https://wa.me/491234"), None);
    }
}
