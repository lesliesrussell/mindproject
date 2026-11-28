// Gives mind.exe its icon and version details on Windows. Does nothing when
// building for any other system.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/mind.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon/mind.ico");
    res.set("ProductName", "mind");
    res.set("FileDescription", "mind — keyboard-driven mind maps and diagrams");
    if let Err(e) = res.compile() {
        // A missing resource compiler should not stop the build: the app
        // works the same, it just has the default icon.
        println!("cargo:warning=could not add the Windows icon: {e}");
    }
}
