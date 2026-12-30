#[path = "build_support/setup.rs"]
mod setup;
use std::{env, path::PathBuf};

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
    println!("cargo:rerun-if-changed=src/setup/kinds.rs");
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

fn main() {
    wheel_sources();
    setup_pages();
    println!("cargo:rerun-if-changed=build.rs");
}
