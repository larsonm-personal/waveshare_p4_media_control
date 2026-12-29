use std::{env, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../../bindings/documents.json");
    for script in ["pages.py", "handsets.py", "documents.py", "controls.py"] {
        println!("cargo:rerun-if-changed=../../bindings/{script}");
        println!("cargo:rerun-if-env-changed=PUCK_PYTHON");
        let result = Command::new(env::var_os("PUCK_PYTHON").unwrap_or_else(|| "python".into()))
            .arg("-B")
            .arg(format!("../../bindings/{script}"))
            .arg(env::var_os("OUT_DIR").unwrap())
            .status()
            .expect("Python 3.11+ is required to generate page accessors");
        assert!(result.success(), "Input generation failed");
    }
}
