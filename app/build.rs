//! Gives the exe its icon and name in Windows.

fn main() {
    println!("cargo::rerun-if-changed=art/exe.rc");
    println!("cargo::rerun-if-changed=art/icon.ico");
    println!("cargo::rerun-if-env-changed=WINDRES");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") && std::env::var_os("WINDRES").is_none() {
        // Cargo can find the MSVC linker even when the SDK bin directory isn't on PATH.
        let out = format!("{}/exe.res", std::env::var("OUT_DIR").unwrap());
        let mut compilers = vec![std::path::PathBuf::from("rc.exe")];
        if let Some(root) = std::env::var_os("ProgramFiles(x86)") {
            let bin = std::path::PathBuf::from(root).join(r"Windows Kits\10\bin");
            if let Ok(entries) = std::fs::read_dir(bin) {
                let mut sdk: Vec<_> = entries.flatten()
                    .map(|e| e.path().join("x64/rc.exe")).filter(|p| p.is_file()).collect();
                sdk.sort();
                compilers.extend(sdk.into_iter().rev());
            }
        }
        for rc in compilers {
            if let Ok(status) = std::process::Command::new(rc).args(["/nologo", "/fo", &out, "art/exe.rc"]).status() {
                assert!(status.success(), "Windows resource compilation failed");
                println!("cargo::rustc-link-arg-bins={out}");
                return;
            }
        }
    }
    let out = format!("{}/exe.o", std::env::var("OUT_DIR").unwrap());
    let windres = std::env::var("WINDRES").unwrap_or("windres".into());
    // Without windres the app works the same, only the exe file has no icon.
    match std::process::Command::new(windres).args(["art/exe.rc", "-O", "coff", "-o", &out]).status() {
        Ok(s) if s.success() => println!("cargo::rustc-link-arg-bins={out}"),
        r => println!("cargo::warning=The exe gets no icon, windres did not run: {r:?}"),
    }
}
