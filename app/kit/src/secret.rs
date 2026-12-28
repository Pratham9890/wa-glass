//! A key or password, encrypted by Windows for the current user. The file is
//! of no use on another computer or for another user. Never log it, never
//! show it again, never put it in the settings.

use std::path::Path;

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::*;

fn crypt(data: &[u8], lock: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: Windows only reads `input`, and `out` is copied before it is freed.
    unsafe {
        let ui = CRYPTPROTECT_UI_FORBIDDEN;
        let done = if lock {
            CryptProtectData(&input, None, None, None, None, ui, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, ui, &mut out)
        };
        done.ok()?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(out.pbData.cast()));
        Some(bytes)
    }
}

/// Reads what [`save`] wrote to `file`.
pub fn load(file: &Path) -> Option<String> {
    let text = String::from_utf8(crypt(&std::fs::read(file).ok()?, false)?).ok()?;
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

pub fn save(file: &Path, text: &str) -> Result<(), String> {
    let locked = crypt(text.trim().as_bytes(), true).ok_or("Windows could not encrypt it")?;
    std::fs::write(file, locked).map_err(|e| format!("Can't save it: {e}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_is_not_readable_on_disk() {
        let file = std::env::temp_dir().join(format!("glass-kit-secret-{}.bin", std::process::id()));
        super::save(&file, " secret-123 ").unwrap();
        let raw = std::fs::read(&file).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"secret"));
        assert_eq!(super::load(&file).as_deref(), Some("secret-123"));
        std::fs::remove_file(file).unwrap();
    }
}
