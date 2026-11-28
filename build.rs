//! Windows: the app icon in the executable, for Explorer and the taskbar.

fn main() {
    println!("cargo:rerun-if-changed=assets/brand/icon.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/brand/icon.ico");
        resource.compile().expect("embedding the app icon");
    }
}
