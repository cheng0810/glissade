use std::path::{Path, PathBuf};

#[cfg(windows)]
fn replace(library: &Path, copy: &Path) -> std::io::Result<()> {
    std::fs::copy(library, copy).map(|_| ())
}

/// Elsewhere a Glissade that is running does not protect the file, and would crash if it changed.
/// So it keeps the old one. The date tells later that both are the same.
#[cfg(not(windows))]
fn replace(library: &Path, copy: &Path) -> std::io::Result<()> {
    let part = copy.with_extension("part");
    std::fs::copy(library, &part)?;
    let date = library.metadata()?.modified()?;
    std::fs::File::options()
        .write(true)
        .open(&part)?
        .set_modified(date)?;
    std::fs::rename(part, copy)
}

fn main() {
    // libmpv is loaded at run time from a folder beside the executable.
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let (name, script) = if windows {
        ("libmpv-2.dll", "fetch-mpv.ps1")
    } else {
        ("libmpv.so.2", "fetch-mpv.sh")
    };
    let library = &Path::new(".tools/mpv").join(name);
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
        let copy = folder.join(name);
        let state = |file: &Path| {
            let data = file.metadata().ok()?;
            Some((data.len(), data.modified().ok()?))
        };
        if state(library) != state(&copy) {
            replace(library, &copy).expect("Unable to copy libmpv");
        }
    } else {
        println!("cargo:warning=libmpv is missing. Run {script}, then build again.");
    }
    if !windows {
        let fonts = Path::new("assets/linux/inter");
        println!("cargo:rerun-if-changed={}", fonts.display());
        let folder = folder.with_file_name("fonts");
        std::fs::create_dir_all(&folder).expect("Unable to create the fonts folder");
        for font in fonts
            .read_dir()
            .expect("Unable to read the fonts")
            .flatten()
        {
            replace(&font.path(), &folder.join(font.file_name())).expect("Unable to copy a font");
        }
    }
    println!("cargo:rerun-if-changed=lang");
    let configuration = slint_build::CompilerConfiguration::new()
        .with_bundled_translations("lang")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/main.slint", configuration)
        .expect("Unable to compile the Glissade UI");
    println!("cargo:rerun-if-changed=assets/icons/app.ico");
    if !windows {
        // By its full name, because the short one needs development packages.
        println!("cargo:rustc-link-arg=-l:libGL.so.1");
    }
    if windows {
        winresource::WindowsResource::new()
            .set_icon("assets/icons/app.ico")
            .set("ProductName", "Glissade")
            .set("FileDescription", "Glissade")
            .compile()
            .expect("Unable to embed the icon. Install the MinGW-w64 resource tools.");
    }
}
