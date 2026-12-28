//! The colors and pictures of chats: yours, and the ones others share.

use super::*;
use whatsapp_rust::download::Downloadable;
use whatsapp_rust::types::chat_theme::{ChatTheme, ChatWallpaper};

/// Pictures behind chats have at most so many pixels on a side.
const SIDE: u32 = 1920;

/// The reference to a shared picture. It does not say how long the file is.
struct Shared {
    path: String,
    key: Vec<u8>,
    sealed: Vec<u8>,
    open: Vec<u8>,
}

impl Downloadable for Shared {
    fn direct_path(&self) -> Option<&str> {
        Some(&self.path)
    }
    fn media_key(&self) -> Option<&[u8]> {
        Some(&self.key)
    }
    fn file_enc_sha256(&self) -> Option<&[u8]> {
        Some(&self.sealed)
    }
    fn file_sha256(&self) -> Option<&[u8]> {
        Some(&self.open)
    }
    fn file_length(&self) -> Option<u64> {
        None
    }
    fn app_info(&self) -> MediaType {
        MediaType::ChatWallpaperImage
    }
}

fn small(bytes: &[u8]) -> Option<Vec<u8>> {
    let p = glass_kit::pics::upright(bytes)?.0;
    let p = if p.width().max(p.height()) > SIDE { p.thumbnail(SIDE, SIDE) } else { p };
    let mut out = Vec::new();
    glass_kit::image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::Cursor::new(&mut out), 88).encode_image(&p.to_rgb8()).ok()?;
    Some(out)
}

impl Inner {
    /// Your own choice for a chat. Reads and writes files: not in a hurry.
    pub(super) fn look(&self, chat: &str, paint: Option<u8>, wall: Option<PathBuf>) {
        let mut change = ChatChange { paint, ..Default::default() };
        if let Some(path) = wall {
            if path.as_os_str().is_empty() {
                change.wall = Some(String::new());
            } else {
                match std::fs::read(&path).ok().and_then(|b| self.keep_wall(chat, &b)) {
                    Some(file) => change.wall = Some(file),
                    None => self.say(News::Problem("This picture can't be opened".into())),
                }
            }
        }
        self.new_look(chat, change);
    }

    /// Puts it into the database and takes the old picture away.
    fn new_look(&self, chat: &str, change: ChatChange) {
        let old = self.store.chat(chat).ok().flatten().map(|c| c.wall).unwrap_or_default();
        let gone = change.wall.as_ref().is_some_and(|w| *w != old);
        self.chat_row(chat, chat.ends_with("@g.us"), change);
        let old = Path::new(&old);
        // Only files this app made itself.
        if gone && old.parent() == Some(self.folder.join("walls").as_path()) {
            let _ = std::fs::remove_file(old);
        }
    }

    /// Copies a picture into the folder of the account and says where it is.
    fn keep_wall(&self, chat: &str, bytes: &[u8]) -> Option<String> {
        let folder = self.folder.join("walls");
        let name = chat.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        // A new name every time, so the window sees that it is another one.
        let file = folder.join(format!("{name}-{}.jpg", new_id()));
        std::fs::create_dir_all(&folder).ok()?;
        std::fs::write(&file, small(bytes)?).ok()?;
        Some(file.to_string_lossy().into_owned())
    }

    pub(super) async fn share_wall(&self, client: &Client, chat: &str) {
        let file = self.store.chat(chat).ok().flatten().map(|c| c.wall).filter(|w| !w.is_empty());
        let (Some(bytes), Ok(jid)) = (file.and_then(|f| std::fs::read(f).ok()), Jid::from_str(chat)) else {
            return self.say(News::Problem("The picture no longer exists".into()));
        };
        if client.chat_themes().set_custom_image(jid, bytes, None, Some(0.5)).await.is_err() {
            self.say(News::Problem("The picture couldn't be sent. Only you see it.".into()));
        }
    }

    /// Somebody changed the look of a chat for everybody in it.
    pub(super) async fn dressed(self: &Arc<Self>, client: &Client, chat: &str, theme: Option<ChatTheme>) {
        let mut change = ChatChange { paint: Some(0), wall: Some(String::new()), ..Default::default() };
        if let Some(theme) = theme {
            // A colour we don't know is the plain one, not the one it had.
            change.paint = Some(theme.color_scheme_id.as_deref().and_then(crate::model::paint_named).unwrap_or(0));
            match theme.wallpaper {
                Some(ChatWallpaper::Custom { direct_path, media_key, file_enc_sha256, file_sha256, .. }) => {
                    let shared = Shared { path: direct_path, key: media_key, sealed: file_enc_sha256, open: file_sha256 };
                    let Ok(bytes) = client.download(&shared, DownloadLimits::default()).await else { return };
                    let (me, to) = (self.clone(), chat.to_string());
                    change.wall = tokio::task::spawn_blocking(move || me.keep_wall(&to, &bytes)).await.ok().flatten();
                }
                // The pictures of the phone's own list are not on this PC, so
                // the one here goes: the empty wall from above clears it.
                Some(ChatWallpaper::Stock { .. } | ChatWallpaper::Animated { .. }) => {}
                _ => {}
            }
        }
        self.new_look(chat, change);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_gets_smaller() {
        let p = glass_kit::image::DynamicImage::new_rgb8(4000, 1000);
        let mut png = Vec::new();
        p.write_to(&mut std::io::Cursor::new(&mut png), glass_kit::image::ImageFormat::Png).unwrap();
        let p = glass_kit::image::load_from_memory(&small(&png).unwrap()).unwrap();
        assert_eq!((p.width(), p.height()), (SIDE, 480));
        assert!(small(b"no picture").is_none());
    }
}
