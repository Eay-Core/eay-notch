//! The provider logos as one table, and the icon of the Windows executable.

use std::fmt::Write;

fn main() {
    println!("cargo:rerun-if-changed=assets/providers");
    println!("cargo:rerun-if-changed=assets/eay-notch.ico");
    let dir = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/providers");
    let mut table = String::from("&[");
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|e| e == "png") {
            write!(table, "({:?}, include_bytes!({path:?})),", path.file_stem().unwrap()).unwrap();
        }
    }
    table += "]";
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("logos.rs"), table).unwrap();

    // By host, not by target: the resource compiler comes with the Windows SDK.
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon("assets/eay-notch.ico").compile().unwrap();
}
