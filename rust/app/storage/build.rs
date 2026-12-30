//! Embed the original factory profiles with their dimensions and digests.
//! The storage tests and firmware unpack exactly the same bytes.
use std::{env, path::PathBuf};

fn main() {
    use flate2::{Compression, write::ZlibEncoder};
    use sha2::{Digest, Sha256};
    use std::{fs, io::Write};
    println!("cargo:rerun-if-changed=build.rs");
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
                    .all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'))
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
