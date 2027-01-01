//! On its own, away from the other tests: on a PC without a graphics card Windows fails to
//! clean up after drawing a PDF when the same process has also played a video. All tests
//! have passed by then, but the process ends with an error.
#![cfg(windows)]

#[test]
fn a_page_of_a_pdf() {
    let dir = std::env::temp_dir().join("glass-kit page test");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("one.pdf");
    std::fs::write(&file, glass_kit::shots::A_PDF).unwrap();
    let p = glass_kit::page::first(&file, 200).expect("a page");
    // Windows makes it larger by the scale of the screen.
    assert!(p.width() >= 200);
    // The square on it is red, the paper white.
    assert_eq!(p.get_pixel(p.width() / 2, p.height() / 2).0[..3], [255, 0, 0]);
    assert_eq!(p.get_pixel(5, 5).0[..3], [255, 255, 255]);
    std::fs::write(&file, b"no pdf").unwrap();
    assert!(glass_kit::page::first(&file, 200).is_none());
    let _ = std::fs::remove_dir_all(dir);
}
