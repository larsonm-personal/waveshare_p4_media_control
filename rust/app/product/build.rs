#[path = "build_support/setup.rs"]
mod setup;
use std::{env, path::PathBuf, process::Command};

// Generate the include list from the public file table. A missing input
// fails the build and adding a page needs no second list in the product.
fn wheel_sources() {
    use std::{fmt::Write, fs};
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut items = String::from("[\n");
    for file in &puck_policy::documents::FILES {
        let path = format!("/../../../src/defaults/{}", file.source());
        writeln!(
            items,
            r#"include_str!(concat!(env!("CARGO_MANIFEST_DIR"), {path:?})),"#
        )
        .unwrap();
    }
    items.push(']');
    fs::write(out.join("wheel_sources.rs"), items).unwrap();
}

fn setup_pages() {
    use std::{collections::BTreeMap, fs};
    let root = PathBuf::from("../../../src/defaults/pages/setup");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", root.display());
    println!("cargo:rerun-if-changed=build_support/setup.rs");
    println!("cargo:rerun-if-changed=src/config/setup/kinds.rs");
    let mut pages = BTreeMap::new();
    for item in fs::read_dir(root).unwrap() {
        let path = item.unwrap().path();
        if path.extension().is_some_and(|s| s == "json") {
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            pages.insert(name, fs::read_to_string(path).unwrap());
        }
    }
    let source = setup::compile(&pages).expect("valid factory maintenance layout");
    fs::write(out.join("setup.rs"), source).unwrap();
}

fn handset_files() {
    use flate2::{Compression, write::ZlibEncoder};
    use sha2::{Digest, Sha256};
    use std::{fs, io::Write};
    let root = PathBuf::from("../../../modules/image_remote/profiles");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", root.display());
    let mut profiles = fs::read_dir(root)
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.join("profile.jsonc").is_file())
        .collect::<Vec<_>>();
    profiles.sort();
    assert!(!profiles.is_empty());
    let mut items = String::new();
    for path in profiles {
        let id = path.file_name().unwrap().to_str().unwrap();
        assert!(
            (1..=64).contains(&id.len())
                && id
                    .bytes()
                    .all(|c| matches!(c,b'a'..=b'z'|b'0'..=b'9'|b'_'|b'-'))
        );
        let map = fs::read_to_string(path.join("profile.jsonc")).unwrap();
        let svg = fs::read(path.join("face.svg")).unwrap();
        assert!((1..=65536).contains(&map.len()) && (1..=131072).contains(&svg.len()));
        let doc = map
            .lines()
            .filter(|s| !s.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let doc: serde_json::Value = serde_json::from_str(&doc).unwrap();
        assert_eq!(doc["id"], id);
        assert_eq!(doc["image"]["file"], "face.svg");
        assert_eq!(
            doc["image"]["sha256"],
            format!("{:x}", Sha256::digest(&svg)),
            "{id}"
        );
        let mut z = ZlibEncoder::new(Vec::new(), Compression::best());
        z.write_all(map.as_bytes()).unwrap();
        z.write_all(&svg).unwrap();
        let filename = format!("{id}.bin");
        fs::write(out.join(&filename), z.finish().unwrap()).unwrap();
        items.push_str(&format!(
            "Factory{{id:{id:?},map:{},svg:{},compressed:include_bytes!({filename:?})}},\n",
            map.len(),
            svg.len()
        ));
    }
    fs::write(out.join("handsets.rs"), format!("&[{items}]")).unwrap();
}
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
    wheel_sources();
    setup_pages();
    handset_files();
    for var in ["PUCK_PYTHON", "PUCK_BUILD_LABEL", "PUCK_LVGL_SOURCE"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
