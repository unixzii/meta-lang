use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use meta_backend::Output;
use meta_syntax::{Source, ast::Module};

const STDLIB: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/stdlib.rs"));

const RUNTIME: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/runtime.rs"));

pub struct Loader<'a> {
    target: &'a str,
    visited: BTreeSet<PathBuf>,
    libraries: BTreeSet<String>,
    pub sources: Vec<Source>,
    pub module: Module,
}

impl<'a> Loader<'a> {
    pub fn new(target: &'a str) -> Self {
        Self {
            target,
            visited: BTreeSet::new(),
            libraries: BTreeSet::new(),
            sources: Vec::new(),
            module: Module::default(),
        }
    }

    pub fn load(&mut self, input: &Path) -> Result<(), String> {
        let path = input
            .canonicalize()
            .map_err(|e| format!("{}: {e}", input.display()))?;
        if !self.visited.insert(path.clone()) {
            return Ok(());
        }
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.file(Source { path, text })
    }

    fn file(&mut self, source: Source) -> Result<(), String> {
        let file = self.sources.len();
        let dir = source.path.parent().unwrap_or(Path::new(".")).to_owned();
        self.sources.push(source);
        meta_syntax::parse_into(
            &mut self.module,
            file,
            &self.sources[file].text,
            self.target,
        )
        .map_err(|err| err.render(&self.sources))?;
        for import in std::mem::take(&mut self.module.imports) {
            if meta_backend::identifier(&import.text) {
                let name = format!("{}.meta", import.text);
                let Some((_, text)) = STDLIB.iter().find(|(file, _)| *file == name) else {
                    return Err(import
                        .span
                        .error(format!("unknown standard module '{}'", import.text))
                        .render(&self.sources));
                };
                if self.libraries.insert(import.text) {
                    self.file(Source {
                        path: Path::new("stdlib").join(name),
                        text: (*text).into(),
                    })?;
                }
            } else {
                let path = dir.join(&import.text);
                if path.extension().is_none_or(|ext| ext != "meta") {
                    return Err(import
                        .span
                        .error("source imports must end in .meta")
                        .render(&self.sources));
                }
                self.load(&path)?;
            }
        }
        Ok(())
    }

    /// Attach only the imported libraries' hand-written host primitives.
    /// Companion suffixes follow output file names, independent of target IDs.
    pub fn attach_companions(&self, outputs: &mut [Output]) {
        for output in outputs {
            let (dir, suffix) = output.companion;
            for library in &self.libraries {
                let file = format!("{dir}/{library}.{suffix}");
                if let Some((_, text)) = RUNTIME.iter().find(|(path, _)| *path == file) {
                    output.contents.push('\n');
                    output.contents.push_str(text);
                }
            }
        }
    }
}
