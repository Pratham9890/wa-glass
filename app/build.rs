//! Gives the exe its icon and name in Windows.

fn main() {
    println!("cargo::rerun-if-changed=art/exe.rc");
    println!("cargo::rerun-if-changed=art/icon.ico");
    println!("cargo::rerun-if-env-changed=WINDRES");
    let out = format!("{}/exe.o", std::env::var("OUT_DIR").unwrap());
    let windres = std::env::var("WINDRES").unwrap_or("windres".into());
    // Without windres the app works the same, only the exe file has no icon.
    match std::process::Command::new(windres).args(["art/exe.rc", "-O", "coff", "-o", &out]).status() {
        Ok(s) if s.success() => println!("cargo::rustc-link-arg-bins={out}"),
        r => println!("cargo::warning=The exe gets no icon, windres did not run: {r:?}"),
    }
}
