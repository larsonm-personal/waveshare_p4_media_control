use std::{env, path::PathBuf, process::Command};

fn run(cmd: &mut Command) {
    assert!(
        cmd.status()
            .expect("CMake is required for desktop graphics")
            .success(),
        "failed to build the desktop LVGL adapter"
    );
}

fn main() {
    for var in ["PUCK_LVGL_SOURCE", "PUCK_GRAPHICS_LIBS", "CMAKE"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    println!("cargo:rerun-if-changed=build.rs");
    if env::var_os("CARGO_FEATURE_GRAPHICS").is_none()
        || env::var("CARGO_CFG_TARGET_OS").unwrap() == "espidf"
    {
        return;
    }
    for path in [
        "../../bridge",
        "../../../third_party/cmake/lvgl.cmake",
        "../../../third_party/cmake/archive.cmake",
        "../../../third_party/versions.json",
        "../../../desktop/lv_conf.h",
        "../policy/src/picture.rs",
        "src/lvgl/sdk.rs",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let libs = if let Some(path) = env::var_os("PUCK_GRAPHICS_LIBS") {
        PathBuf::from(path)
    } else {
        let cmake = env::var_os("CMAKE").unwrap_or_else(|| "cmake".into());
        let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("graphics");
        let mut configure = Command::new(&cmake);
        configure
            .args(["-S", "../../bridge", "-B"])
            .arg(&dir)
            .arg("-DCMAKE_BUILD_TYPE=Release");
        if let Ok(path) = env::var("PUCK_LVGL_SOURCE") {
            configure.arg(format!("-DFETCHCONTENT_SOURCE_DIR_LVGL={path}"));
        }
        run(&mut configure);
        run(Command::new(&cmake)
            .arg("--build")
            .arg(&dir)
            .args([
                "--target",
                "puck_graphics",
                "--config",
                "Release",
                "--parallel",
            ])
            .arg(env::var("NUM_JOBS").unwrap()));
        run(Command::new(&cmake)
            .arg("--install")
            .arg(&dir)
            .args(["--config", "Release", "--component", "Puck", "--prefix"])
            .arg(dir.join("local")));
        dir.join("local/lib")
    };
    if let Ok(files) = std::fs::read_dir(&libs) {
        for entry in files.flatten() {
            println!("cargo:rerun-if-changed={}", entry.path().display());
        }
    }
    println!("cargo:rustc-link-search=native={}", libs.display());
    println!("cargo:rustc-link-lib=static=puck_graphics");
    println!("cargo:rustc-link-lib=static=lvgl");
}
