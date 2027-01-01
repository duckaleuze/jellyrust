//! Gives the Windows program its icon and details. Does nothing elsewhere.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=assets/jellyrust.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/jellyrust.ico")
        .set("ProductName", "Jellyrust")
        .set("FileDescription", "Jellyrust")
        .set("LegalCopyright", "GPL-3.0-or-later")
        .compile()
        .expect("couldn't add the icon");
}
