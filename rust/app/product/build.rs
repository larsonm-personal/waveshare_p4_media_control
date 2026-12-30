use std::{env, path::PathBuf, process::Command};

fn dashboard() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let web = PathBuf::from("../../../modules/local_admin/web");
    let lvgl = PathBuf::from(env::var_os("PUCK_LVGL_SOURCE").expect("Firmware needs LVGL assets"));
    let python = env::var_os("PUCK_PYTHON").unwrap_or_else(|| "python".into());
    for path in [
        web.clone(),
        web.join("../room"),
        web.join("../../../desktop/remotes"),
        web.join("../../../desktop/firmware/shared"),
        lvgl.join("src/font/lv_symbol_def.h"),
        lvgl.join("scripts/built_in_font"),
    ] {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    let script = if env::var_os("CARGO_FEATURE_OTA").is_some() {
        "pack_scripts.py"
    } else {
        "pack_room.py"
    };
    let rc = Command::new(python)
        .arg("-B")
        .arg(web.join(script))
        .arg(out.join("dashboard.rs"))
        .arg(lvgl)
        .status()
        .unwrap();
    assert!(rc.success(), "failed to bundle Webmin");
}
fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "espidf"
        && (env::var_os("CARGO_FEATURE_LIVE").is_some()
            || env::var_os("CARGO_FEATURE_OTA").is_some()
            || env::var_os("CARGO_FEATURE_BOARD").is_some())
    {
        dashboard();
    }
    for var in ["PUCK_PYTHON", "PUCK_BUILD_LABEL", "PUCK_LVGL_SOURCE"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
