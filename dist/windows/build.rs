// Shared by the GUI and background process, including portable ZIP builds.
fn main() {
    const ICON: &str = "../../assets/synbad.ico";
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let name = match env!("CARGO_PKG_NAME") {
        "synbadd" => "Synbad Background Service",
        _ => "Synbad",
    };
    winresource::WindowsResource::new()
        .set_icon(ICON)
        .set("ProductName", "Synbad")
        .set("FileDescription", name)
        .set("CompanyName", "Synbad Contributors")
        .set("OriginalFilename", concat!(env!("CARGO_PKG_NAME"), ".exe"))
        .compile()
        .expect("embed Synbad icon and version information");
}
