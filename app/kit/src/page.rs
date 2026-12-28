//! The first page of a PDF as a picture.

use std::path::Path;

use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
use windows::core::HSTRING;

/// Draws it about `wide` pixels wide. Windows reads only what it needs of the file.
/// Takes a moment: call it in a job. `None` if it is locked or no PDF.
pub fn first(path: &Path, wide: u32) -> Option<image::RgbaImage> {
    let draw = || -> windows::core::Result<Vec<u8>> {
        // It only takes whole paths written the way of Windows.
        let path = std::path::absolute(path).unwrap_or(path.into());
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_path()))?.get()?;
        let page = PdfDocument::LoadFromFileAsync(&file)?.get()?.GetPage(0)?;
        let how = PdfPageRenderOptions::new()?;
        // Nobody needs a very long page in full.
        let s = page.Size()?;
        let high = (wide as f32 * s.Height / s.Width.max(1.0)).min(wide as f32 * 4.0);
        how.SetDestinationWidth(wide)?;
        how.SetDestinationHeight(high.max(1.0) as u32)?;
        let to = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&to, &how)?.get()?;
        let size = to.Size()? as u32;
        let reader = DataReader::CreateDataReader(&to.GetInputStreamAt(0)?)?;
        reader.LoadAsync(size)?.get()?;
        let mut data = vec![0; size as usize];
        reader.ReadBytes(&mut data)?;
        Ok(data)
    };
    let data = draw().ok()?;
    Some(image::load_from_memory(&data).ok()?.to_rgba8())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_page_of_a_pdf() {
        let dir = std::env::temp_dir().join("glass-kit page test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("one.pdf");
        std::fs::write(&file, super::super::shots::A_PDF).unwrap();
        let p = super::first(&file, 200).expect("a page");
        // Windows makes it larger by the scale of the screen.
        assert!(p.width() >= 200);
        // The square on it is red, the paper white.
        assert_eq!(p.get_pixel(p.width() / 2, p.height() / 2).0[..3], [255, 0, 0]);
        assert_eq!(p.get_pixel(5, 5).0[..3], [255, 255, 255]);
        std::fs::write(&file, b"no pdf").unwrap();
        assert!(super::first(&file, 200).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
