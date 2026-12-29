//! Embed the standard library's Meta sources in the compiler.
use std::{env, fs, path::PathBuf};

fn main() {
    let dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../stdlib");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut paths: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|item| item.unwrap().path())
        .filter(|path| !path.file_name().unwrap().to_string_lossy().starts_with('.'))
        .collect();
    paths.sort();

    let mut sources = String::from("&[\n");
    for path in paths {
        assert!(
            path.extension().is_some_and(|ext| ext == "meta"),
            "stdlib must contain only Meta sources: {}",
            path.display()
        );
        let name = path.file_name().unwrap().to_str().unwrap();
        sources.push_str(&format!("    ({name:?}, include_str!({path:?})),\n"));
    }
    sources.push_str("]\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("stdlib.rs"), sources).unwrap();
}
