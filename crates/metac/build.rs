//! Embed source modules and hand-written host support separately so metac
//! can be distributed without its source tree or workspace-relative paths.
use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn files(dir: &Path) -> Vec<PathBuf> {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut paths: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|item| item.unwrap().path())
        .filter(|path| !path.file_name().unwrap().to_string_lossy().starts_with('.'))
        .collect();
    paths.sort();
    paths
}

fn embed(table: &mut String, name: &str, file: &Path) {
    table.push_str(&format!("    ({name:?}, include_str!({file:?})),\n"));
}

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut sources = String::from("&[\n");
    for path in files(&root.join("stdlib")) {
        assert!(
            path.extension().is_some_and(|ext| ext == "meta"),
            "stdlib must contain only Meta sources: {}",
            path.display()
        );
        embed(
            &mut sources,
            path.file_name().unwrap().to_str().unwrap(),
            &path,
        );
    }
    sources.push_str("]\n");
    fs::write(out.join("stdlib.rs"), sources).unwrap();

    let mut runtime = String::from("&[\n");
    for dir in files(&root.join("runtime"))
        .into_iter()
        .filter(|path| path.is_dir())
    {
        for path in files(&dir) {
            let name = format!(
                "{}/{}",
                dir.file_name().unwrap().to_str().unwrap(),
                path.file_name().unwrap().to_str().unwrap()
            );
            embed(&mut runtime, &name, &path);
        }
    }
    runtime.push_str("]\n");
    fs::write(out.join("runtime.rs"), runtime).unwrap();
}
