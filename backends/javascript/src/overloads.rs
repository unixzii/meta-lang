//! Meta calls target one implementation directly. Only host entry points
//! dispatch at runtime, and only when their accepted JS values are disjoint.
use super::*;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(PartialEq, Eq)]
enum Shape<'a> {
    Any,
    Primitive(&'static str),
    Object,
    Native(&'static str),
    Class(&'a str),
}

fn shape(module: &Module, ty: Ty) -> Shape<'_> {
    match module.kind(module.tcx.required(ty)) {
        TyKind::I64 | TyKind::U64 => Shape::Primitive("bigint"),
        _ if module.tcx.required(ty).numeric() => Shape::Primitive("number"),
        TyKind::Bool => Shape::Primitive("boolean"),
        TyKind::Text => Shape::Primitive("string"),
        TyKind::Function(_) => Shape::Primitive("function"),
        TyKind::Named(name, _) => {
            let data = &module.types[name];
            if let Some(intrinsic) = data.meta.intrinsic {
                return match intrinsic {
                    Intrinsic::StringIndex | Intrinsic::UnicodeScalar => Shape::Primitive("number"),
                    Intrinsic::List | Intrinsic::MutableList => Shape::Native("Array"),
                    Intrinsic::Map | Intrinsic::MutableMap => Shape::Native("globalThis.Map"),
                    Intrinsic::Set | Intrinsic::MutableSet => Shape::Native("globalThis.Set"),
                    _ => Shape::Any,
                };
            }
            match data.kind {
                Kind::Enum if !data.has_payload() => Shape::Primitive("string"),
                Kind::Class if !data.meta.host => Shape::Class(name),
                _ if data.meta.host => Shape::Any,
                _ => Shape::Object,
            }
        }
        _ => Shape::Any,
    }
}

fn disjoint(module: &Module, a: Ty, b: Ty) -> bool {
    if a != module.tcx.required(a) && b != module.tcx.required(b) {
        return false;
    }
    use Shape::*;
    match (shape(module, a), shape(module, b)) {
        (Any, _) | (_, Any) | (Class(_) | Native(_), Object) | (Object, Class(_) | Native(_)) => {
            false
        }
        (a, b) => a != b,
    }
}

pub(super) fn guard(module: &Module, f: &Function) -> String {
    let mut tests = vec![format!("__metaArgs.length === {}", f.params.len())];
    for (i, p) in f.params.iter().enumerate() {
        let arg = format!("__metaArgs[{i}]");
        let test = match shape(module, p.ty) {
            Shape::Any => continue,
            Shape::Primitive(kind) => format!("typeof {arg} === \"{kind}\""),
            Shape::Object => format!("{arg} !== null && typeof {arg} === \"object\""),
            Shape::Native("Array") => format!("Array.isArray({arg})"),
            Shape::Class(name) | Shape::Native(name) => format!("{arg} instanceof {name}"),
        };
        tests.push(if module.tcx.required(p.ty) == p.ty {
            test
        } else {
            format!("({arg} === null || {test})")
        });
    }
    tests.join(" && ")
}

pub(super) fn overloaded(module: &Module, f: &Function) -> bool {
    let scope =
        f.id.owner
            .as_ref()
            .map_or(&module.functions, |n| &module.types[n].methods);
    scope.overloads(&f.id.name).len() > 1
}

pub(super) fn internal(f: &Function) -> String {
    format!("__metaOverload{}_{}", f.id.index, f.name.text)
}

pub(super) fn function(module: &Module, f: &Function) -> String {
    if overloaded(module, f)
        && (!f.meta.host
            || f.meta
                .native
                .as_ref()
                .is_some_and(|a| option(a, "module").is_some()))
    {
        symbol(&f.meta, &internal(f))
    } else {
        symbol(&f.meta, f.meta.js_name.as_deref().unwrap_or(&f.id.name))
    }
}

#[derive(Default)]
pub(super) struct Dispatch {
    // An implementation must expose the same JS entry point as each requirement it implements.
    aliases: BTreeMap<Rc<FunctionId>, String>,
    bridges: BTreeMap<Rc<FunctionId>, Vec<String>>,
}

impl Dispatch {
    pub fn new(module: &Module) -> Result<Self> {
        let mut plan = Self::default();
        for f in module.functions() {
            if f.overrides {
                let base = original(module, f);
                plan.aliases.insert(
                    f.id.clone(),
                    native_name(&base.meta, &base.id.name).to_owned(),
                );
            }
            if let Some(name) = &f.meta.js_name {
                if !identifier(name)
                    || reserved(name)
                    || name.starts_with("__meta")
                    || matches!(
                        name.as_str(),
                        "constructor" | "__proto__" | "prototype" | "then"
                    )
                    || (f.is_init()
                        && matches!(name.as_str(), "name" | "length" | "caller" | "arguments"))
                {
                    return Err(f
                        .name
                        .span
                        .error(format!("invalid JavaScript export name '{name}'")));
                }
                plan.aliases.insert(f.id.clone(), name.clone());
            }
        }
        let overloaded_methods = module
            .types
            .values()
            .flat_map(|data| data.methods.groups())
            .filter(|g| g.len() > 1)
            .map(|g| g[0].id.name.as_str())
            .collect::<BTreeSet<_>>();
        for data in module.types.values().filter(|d| {
            matches!(d.kind, Kind::Class | Kind::Data)
                && !d.interfaces.is_empty()
                && d.meta.intrinsic.is_none()
        }) {
            for view in module.interfaces(&data.ty) {
                let parent = &module.types[module.name(view)];
                let subst = module.member_subst(view, data.ty);
                for req in parent.methods.values() {
                    let Some(witness) = module.implementation(data, req, &subst) else {
                        continue;
                    };
                    // A private interface has no structural host callers. Give
                    // each requirement its own slot even if JS erases the types.
                    if !parent.meta.exported {
                        if !overloaded_methods.contains(req.id.name.as_str()) {
                            continue;
                        }
                        let slot = format!(
                            "__metaWitness{}${}${}",
                            req.id.index, parent.name.text, req.id.name
                        );
                        plan.aliases.insert(req.id.clone(), slot.clone());
                        plan.bridges
                            .entry(witness.id.clone())
                            .or_default()
                            .push(slot);
                        continue;
                    }
                    let name = plan.name(req).to_owned();
                    if let Some(old) = plan.aliases.insert(witness.id.clone(), name.clone())
                        && name != old
                    {
                        return Err(witness.name.span.error(format!("incompatible JavaScript names '{old}' and '{name}' for interface method")));
                    }
                }
            }
        }
        plan.validate(module, None, &module.functions)?;
        for data in module
            .types
            .values()
            .filter(|d| !d.meta.host && d.meta.intrinsic.is_none())
        {
            plan.validate(module, Some(data), &data.methods)?;
            if data.kind == Kind::Interface && data.meta.exported && !data.interfaces.is_empty() {
                plan.validate_inherited(module, data)?;
            }
        }
        Ok(plan)
    }

    pub fn name<'a>(&'a self, f: &'a Function) -> &'a str {
        self.aliases.get(&f.id).map_or(&f.id.name, String::as_str)
    }

    pub fn bridges(&self, f: &Function) -> &[String] {
        self.bridges
            .get(&f.id)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn exposed(&self, f: &Function) -> bool {
        f.meta.exported || self.aliases.contains_key(&f.id)
    }

    fn validate_inherited(&self, module: &Module, data: &Nominal) -> Result<()> {
        let mut seen = BTreeMap::<_, Vec<Vec<Ty>>>::new();
        for view in std::iter::once(data.ty).chain(module.interfaces(&data.ty)) {
            let parent = &module.types[module.name(view)];
            let subst = module.member_subst(view, data.ty);
            for method in parent.methods.values() {
                let name = self.name(method);
                let params = method
                    .params
                    .iter()
                    .map(|p| module.tcx.substitute(p.ty, &subst))
                    .collect::<Vec<_>>();
                let group = seen.entry(name).or_default();
                if group.iter().any(|other| {
                    other.len() == params.len()
                        && !params
                            .iter()
                            .zip(other)
                            .any(|(&a, &b)| disjoint(module, a, b))
                }) {
                    return Err(data.name.span.error(format!("JavaScript cannot distinguish inherited overloads of '{name}'. Use @jsName(\"...\") on the requirement")));
                }
                group.push(params);
            }
        }
        Ok(())
    }

    fn validate(&self, module: &Module, owner: Option<&Nominal>, scope: &Functions) -> Result<()> {
        let mut used = BTreeMap::new();
        for f in scope
            .values()
            .filter(|f| self.exposed(f) && f.meta.intrinsic.is_none())
        {
            let name = self.name(f);
            if let Some(base) = owner.and_then(|ty| ty.base.as_ref())
                && !f.overrides
                && !f.is_init()
                && module.types[base]
                    .methods
                    .values()
                    .any(|parent| native_name(&parent.meta, &parent.id.name) == name)
            {
                return Err(f.name.span.error(format!("JavaScript member '{name}' would shadow an inherited method. Use @jsName(\"...\")")));
            }
            if name != f.id.name
                && (scope.contains_key(name)
                    || owner.map_or_else(
                        || module.types.contains_key(name),
                        |d| d.field(name).is_some(),
                    ))
            {
                return Err(f
                    .name
                    .span
                    .error(format!("duplicate JavaScript export '{name}'")));
            }
            if let Some(other) = used.insert(name, &f.id.name)
                && other != &f.id.name
            {
                return Err(f
                    .name
                    .span
                    .error(format!("duplicate JavaScript export '{name}'")));
            }
            for other in &scope.overloads(&f.id.name)[..f.id.index] {
                if self.exposed(other)
                    && self.name(other) == name
                    && f.params.len() == other.params.len()
                    && !f
                        .params
                        .iter()
                        .zip(&other.params)
                        .any(|(a, b)| disjoint(module, a.ty, b.ty))
                {
                    return Err(f.name.span.error(format!(
                        "JavaScript cannot distinguish overloads of '{}'. Use @jsName(\"...\") to export a separate entry point", f.name.text)));
                }
            }
        }
        Ok(())
    }

    pub fn groups<'a>(&'a self, functions: &'a [Function]) -> BTreeMap<&'a str, Vec<&'a Function>> {
        let mut entries = BTreeMap::<_, Vec<_>>::new();
        for f in functions.iter().filter(|f| self.exposed(f)) {
            entries.entry(self.name(f)).or_default().push(f);
        }
        entries
    }
}

impl Generator<'_> {
    pub(super) fn wrappers(&self, scope: &Functions, w: &mut Writer) {
        for group in scope.groups().filter(|g| g.len() > 1 && !g[0].is_init()) {
            let member = group[0].id.owner.is_some();
            for (name, variants) in self.dispatch.groups(group) {
                let prefix = if member { "" } else { "export function " };
                let receiver = if member { "this." } else { "" };
                w.blank();
                if !member && let [only] = variants.as_slice() {
                    w.line(format!("export {{ {} as {name} }};", internal(only)));
                    continue;
                }
                w.open(format!("{prefix}{name}(...__metaArgs)"));
                for f in variants {
                    w.line(format!(
                        "if ({}) return {receiver}{}(...__metaArgs);",
                        guard(self.module, f),
                        if member { self.method(f) } else { internal(f) }
                    ));
                }
                w.line(format!(
                    "throw new TypeError(\"No matching overload for {name}\");"
                ));
                w.close();
            }
        }
    }
}
