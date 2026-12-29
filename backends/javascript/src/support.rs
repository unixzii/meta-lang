//! Compiler helpers are plain top-level functions. Resolve dependencies
//! transitively so importing a scalar or collection type needs no boilerplate.
use super::*;

const RUNTIME: &[&str] = &[
    include_str!("runtime/arithmetic.mjs"),
    include_str!("runtime/callback.mjs"),
    include_str!("runtime/float32.mjs"),
    include_str!("runtime/uint8.mjs"),
    include_str!("runtime/text.mjs"),
    include_str!("../../../runtime/javascript/collections-operations.mjs"),
];

pub(super) fn emit(js: &mut String, code: &str, module: &Module) {
    let functions: Vec<_> = RUNTIME
        .iter()
        .flat_map(|source| source.trim().split("\n\n"))
        .map(|function| {
            let name = function
                .strip_prefix("function ")
                .unwrap()
                .split_once('(')
                .unwrap()
                .0;
            (name, function)
        })
        .collect();
    let mut needed = BTreeSet::new();
    if module
        .functions
        .values()
        .any(|f| f.meta.trusted && f.meta.host && native_name(&f.meta, &f.id.name) == "parseJSON")
    {
        needed.insert("__metaText");
    }
    fn references<'a>(source: &'a str, needed: &mut BTreeSet<&'a str>) {
        for word in source.split(|c: char| c != '_' && !c.is_ascii_alphanumeric()) {
            if word.starts_with("__meta") {
                needed.insert(word);
            }
        }
    }
    references(code, &mut needed);
    let mut emitted = BTreeSet::new();
    loop {
        let count = emitted.len();
        for &(name, source) in &functions {
            if needed.contains(name) && emitted.insert(name) {
                js.push_str(source);
                js.push_str("\n\n");
                references(source, &mut needed);
            }
        }
        if count == emitted.len() {
            break;
        }
    }
}

/// Keep only the embedded helper bodies referenced by lowered expressions.
/// Initializers own a pool and a separate list of root expressions.
#[derive(Default)]
pub(super) struct Usage {
    pub(super) copies: BTreeSet<String>,
    calls: BTreeSet<std::rc::Rc<FunctionId>>,
}

impl Usage {
    pub(super) fn collect(module: &Module) -> Self {
        let mut usage = Self::default();
        for f in module.functions().filter(|f| f.emitted()) {
            let helper = match &f.id.owner {
                Some(owner) => {
                    let meta = &module.types[owner].meta;
                    meta.intrinsic.is_some() || meta.host
                }
                None => f.meta.trusted && !f.meta.exported,
            };
            if !helper {
                usage.visit(module, f.pool.nodes.as_slice());
            }
        }
        for init in module.types.values().flat_map(|d| &d.initializers) {
            usage.visit(module, init.pool.nodes.as_slice());
            usage.visit(module, &init.fields);
            if let Some((_, args)) = &init.super_call {
                usage.visit(module, args);
            }
        }
        usage
    }

    fn visit(&mut self, module: &Module, nodes: &[Expr]) {
        for expr in nodes {
            match &expr.node {
                Node::Closure(c) => self.visit(module, c.pool.nodes.as_slice()),
                Node::Call {
                    target: Target::Copy(_),
                    ..
                } => {
                    self.copies.insert(module.name(expr.ty).to_owned());
                }
                Node::Call {
                    target: Target::Function(id),
                    ..
                }
                | Node::FunctionRef(id)
                    if self.calls.insert(id.clone()) =>
                {
                    self.visit(module, module.function(id).pool.nodes.as_slice());
                }
                _ => {}
            }
        }
    }

    pub(super) fn helper(&self, f: &Function) -> bool {
        f.meta.has_body && f.meta.intrinsic.is_none() && self.calls.contains(&f.id)
    }
}
