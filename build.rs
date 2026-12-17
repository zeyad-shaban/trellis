//! Embeds the app icon and Windows version info into the executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    res.set("ProductName", "Trellis");
    res.set("FileDescription", "Trellis - local planner");
    res.set("OriginalFilename", "trellis.exe");
    res.set("CompanyName", "zeyad-shaban");
    res.set("LegalCopyright", "MIT License");
    res.set("Comments", "Calm, local-only desktop planner: projects, calendar, habits and notes.");
    res.set_version_info(winresource::VersionInfo::PRODUCTVERSION, version_u64());
    res.set_version_info(winresource::VersionInfo::FILEVERSION, version_u64());
    res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
    res.set("FileVersion", env!("CARGO_PKG_VERSION"));
    if let Err(e) = res.compile() {
        panic!("failed to embed Windows resources (icon / version info): {e}");
    }
}

/// `0.1.1` -> 0.1.1.0 packed as four 16-bit words.
fn version_u64() -> u64 {
    let mut parts = env!("CARGO_PKG_VERSION")
        .split('.')
        .map(|p| p.parse::<u64>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    (major << 48) | (minor << 32) | (patch << 16)
}
