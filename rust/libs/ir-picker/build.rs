#[cfg(feature = "beamhound")]
fn main() {
    use std::{env, path::PathBuf};
    println!("cargo:rerun-if-env-changed=BEAMHOUND_SOURCE");
    let source = PathBuf::from(
        env::var_os("BEAMHOUND_SOURCE")
            .expect("Use the pinned Beamhound source from CMake or set BEAMHOUND_SOURCE"),
    )
    .join("src");
    let mut build = cxx_build::bridge("src/bridge.rs");
    build
        .std("c++17")
        .include(&source)
        .flag_if_supported("/utf-8");
    for file in ["ir", "irfile", "index", "builder", "matcher"] {
        build.file(source.join("core").join(format!("{file}.cpp")));
    }
    build.compile("beamhound");
    println!("cargo:rerun-if-changed=src/bridge.rs");
    println!("cargo:rerun-if-changed=src/bridge.hpp");
    println!("cargo:rerun-if-changed={}", source.join("core").display());
}
#[cfg(not(feature = "beamhound"))]
fn main() {}
