//! Keeps only what the analysis needs from CCP's static data, so the page stays small.

use serde_json::{json, Value};
use std::{env, fs, path::Path};

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    for (file, list, keys) in [
        ("vigil_dscan_dictionary.json", "types", &["id", "name", "group", "vigilClass"][..]),
        ("vigil_npc_names.json", "npcs", &["id"][..]),
    ] {
        let path = format!("../../data/sde/{file}");
        println!("cargo:rerun-if-changed={path}");
        let all: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let small: Vec<Value> = all[list].as_array().unwrap().iter().map(|x| keys.iter().map(|k| (k.to_string(), x[*k].clone())).collect()).collect();
        fs::write(Path::new(&out).join(file), json!({ list: small }).to_string()).unwrap();
    }
}
