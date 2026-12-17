// Puts the SG icon into StreamingGames.exe (shown in Explorer and the taskbar).
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("FileDescription", "Streaming Games");
        res.set("ProductName", "Streaming Games");
        res.compile().expect("could not embed the icon");
    }
}
