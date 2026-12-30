use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var_os("CARGO_FEATURE_IR_PACK").is_some() {
        let root = PathBuf::from("../..");
        let ir = root.join("modules/closet_ir");
        for name in [
            "tests/pack_sample.py",
            "ir_pack.py",
            "ir_pack.rs.in",
            "ir_trial.py",
            "ir_library.py",
            "waveform.py",
            "ir_button.py",
        ] {
            println!("cargo:rerun-if-changed={}", ir.join(name).display());
        }
        println!("cargo:rerun-if-env-changed=PUCK_PYTHON");
        let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("fixture.local.rs");
        let python = env::var_os("PUCK_PYTHON").unwrap_or_else(|| "python".into());
        // Only the fictional journal generator is used, never a private IR library.
        let status = Command::new(python)
            .current_dir(root)
            .args(["-B", "-m", "modules.closet_ir.tests.pack_sample"])
            .arg(output)
            .status()
            .unwrap();
        assert!(status.success(), "cannot generate synthetic IR fixture");
    }
}
