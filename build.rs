use std::path::{Path, PathBuf};

fn main() {
    // libmpv is loaded at run time from a folder beside the executable.
    let library = Path::new(".tools/mpv/libmpv-2.dll");
    println!("cargo:rerun-if-changed={}", library.display());
    let output = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let folder = output
        .ancestors()
        .nth(3)
        .expect("Cargo profile directory")
        .join("mpv");
    if library.exists() {
        std::fs::create_dir_all(&folder).expect("Unable to create the mpv folder");
        std::fs::copy(library, folder.join("libmpv-2.dll")).expect("Unable to copy libmpv");
    } else {
        println!("cargo:warning=libmpv is missing. Run fetch-mpv.ps1, then build again.");
    }
    slint_build::compile("ui/main.slint").expect("Unable to compile the Glide UI");
}
