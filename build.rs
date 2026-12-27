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
        // A Glissade that is running keeps the file from being replaced, which it rarely needs.
        let copy = folder.join("libmpv-2.dll");
        let state = |file: &Path| {
            let data = file.metadata().ok()?;
            Some((data.len(), data.modified().ok()?))
        };
        if state(library) != state(&copy) {
            std::fs::copy(library, copy).expect("Unable to copy libmpv");
        }
    } else {
        println!("cargo:warning=libmpv is missing. Run fetch-mpv.ps1, then build again.");
    }
    println!("cargo:rerun-if-changed=lang");
    let configuration = slint_build::CompilerConfiguration::new()
        .with_bundled_translations("lang")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/main.slint", configuration)
        .expect("Unable to compile the Glissade UI");
    println!("cargo:rerun-if-changed=assets/icons/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icons/app.ico")
            .set("ProductName", "Glissade")
            .set("FileDescription", "Glissade")
            .compile()
            .expect("Unable to embed the icon. Install the MinGW-w64 resource tools.");
    }
}
