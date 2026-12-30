//! Keep potentially private emitter settings on stdin.
use json_values::{Json, JsonExt, json};
use puck_config::Result;
use puck_config::{handsets, local, settings};
use std::{
    env,
    io::{self, Read},
};
fn check() -> Result<Json> {
    let mut raw = String::new();
    io::stdin()
        .read_to_string(&mut raw)
        .map_err(|e| e.to_string())?;
    let args: Vec<_> = env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or_default();
    if let [_, role] = args.as_slice()
        && matches!(mode, "--bind" | "--describe")
    {
        let (line, source) = raw.split_once('\n').ok_or("Missing remote selection")?;
        let choice = local(line, false)?;
        let mut doc = local(source, true)?;
        handsets::bind(&mut doc, role, &choice, mode == "--describe")?;
        return Ok(doc);
    }
    let mut doc = local(raw, true)?;
    if matches!(mode, "--room" | "--ir") {
        settings::remotes(&doc)?;
        let selected = doc.get("remotes").cloned().unwrap_or_else(Json::object);
        if mode == "--room" {
            return Ok(selected);
        }
        let mut bindings = json!({ "remotes": selected });
        if doc.contains("roku_ir") {
            bindings["roku_ir"] = doc["roku_ir"].take();
        }
        return Ok(bindings);
    }
    if mode == "--describe" {
        handsets::describe(&mut doc)?;
    } else {
        handsets::parse(&doc)?;
    }
    Ok(doc)
}
fn main() {
    match check() {
        Ok(doc) => println!("{doc}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1)
        }
    }
}
