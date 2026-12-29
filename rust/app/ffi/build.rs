use std::{env, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../../bindings");
    println!("cargo:rerun-if-env-changed=PUCK_PYTHON");
    let py = env::var_os("PUCK_PYTHON").unwrap_or_else(|| "python".into());
    let result = Command::new(py)
        .args(["-B", "../../bindings/generate.py"])
        .arg(env::var_os("OUT_DIR").unwrap())
        .status()
        .expect("Python 3.11+ is required to generate the Rust and native bindings");
    assert!(result.success(), "Binding generation failed");
}
