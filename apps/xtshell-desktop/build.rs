fn main() {
    println!("cargo:rerun-if-changed=../../src-tauri/icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon("../../src-tauri/icons/icon.ico");
        res.set("ProductName", "xtshell");
        res.set("FileDescription", "xtshell 2.0");
        res.set("LegalCopyright", "Copyright (c) rayner");
        res.compile().expect("embed Windows icon resources");
    }
}
