//! Library entry point shared by the CLI and integration tests.
mod loader;

use meta_backend::{Backend, Output};
use meta_syntax::{Diagnostic, Source};
use std::path::Path;

/// Register additional targets here. Neither syntax nor analysis knows the set
/// of available targets.
pub fn backends() -> Vec<Box<dyn Backend>> {
    vec![
        Box::new(meta_javascript::JavaScript),
        Box::new(meta_swift::Swift),
    ]
}

pub fn compile(input: &Path, name: &str, backend: &dyn Backend) -> Result<Vec<Output>, String> {
    compile_with_options(input, name, backend, Options::default())
}

#[derive(Default, Clone, Copy)]
pub struct Options {
    pub no_prelude: bool,
    pub use_fallbacks: bool,
}

pub fn compile_with_options(
    input: &Path,
    name: &str,
    backend: &dyn Backend,
    options: Options,
) -> Result<Vec<Output>, String> {
    if !meta_backend::identifier(name) {
        return Err(format!(
            "invalid module name '{name}', use --module with an identifier"
        ));
    }
    let mut loader = loader::Loader::new(backend.name());
    loader.load(input)?;
    loader.core()?;
    if !options.no_prelude {
        loader.prelude()?;
    }
    let mut outputs = generate(
        std::mem::take(&mut loader.module),
        &loader.sources,
        name,
        backend,
        options.use_fallbacks,
    )?;
    loader.attach_companions(&mut outputs);
    Ok(outputs)
}

fn generate(
    items: meta_syntax::ast::Module,
    sources: &[Source],
    name: &str,
    backend: &dyn Backend,
    use_fallbacks: bool,
) -> Result<Vec<Output>, String> {
    let render = |error: Diagnostic| error.render(sources);
    let mut module = meta_sema::analyze(items, backend.name()).map_err(render)?;
    if use_fallbacks {
        for f in module.functions_mut().filter(|f| f.meta.has_body) {
            f.meta.intrinsic = None;
        }
    }
    meta_ir::expand_inline(&mut module).map_err(render)?;
    meta_ir::specialize(&mut module, backend.name() == "js").map_err(render)?;
    backend.generate(&module, name).map_err(render)
}
