fn main() {
    println!("cargo:rerun-if-changed=assets/icon/windows/clickwork.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon/windows/clickwork.ico").set("FileDescription", "Clickwork");
        resource.compile().expect("could not embed the app icon");
    }
}
