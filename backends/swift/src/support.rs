//! Collect host helpers from emitted operations. A reference to a scalar
//! alone does not require its generic protocols or traversal implementation.
use super::*;

impl Features {
    pub(super) fn runtime(&self, w: &mut Writer) {
        use Intrinsic::*;
        if self.optional
            || self.list_lookup
            || self.active.contains(&MutableList)
            || self.active.contains(&MutableMap)
        {
            w.line(include_str!("runtime/Optional.swift"));
            w.blank();
        }
        if self.list_lookup {
            w.line(include_str!("runtime/ListLookup.swift"));
            w.blank();
        }
        if self.list_set {
            w.line("private func __metaSet<T>(_ items: inout [T], _ index: Int32, _ value: T) { items[Int(index)] = value }");
            w.blank();
        }
        if self.list_insert {
            w.line("private func __metaInsert<T>(_ items: inout [T], _ index: Int32, _ value: T) { items.insert(value, at: Int(index)) }");
            w.blank();
        }
        if self.clamp {
            w.line(include_str!("runtime/Clamp.swift"));
            w.blank();
        }
        for (id, source) in [
            (
                MutableList,
                include_str!("../../../runtime/swift/MutableList.swift"),
            ),
            (
                MutableMap,
                include_str!("../../../runtime/swift/MutableMap.swift"),
            ),
            (
                MutableSet,
                include_str!("../../../runtime/swift/MutableSet.swift"),
            ),
            (
                Iterable,
                include_str!("../../../runtime/swift/Traversal.swift"),
            ),
            (
                ListLike,
                include_str!("../../../runtime/swift/ReadList.swift"),
            ),
            (
                MapLike,
                include_str!("../../../runtime/swift/ReadMap.swift"),
            ),
            (
                SetLike,
                include_str!("../../../runtime/swift/ReadSet.swift"),
            ),
        ] {
            if self.active.contains(&id) {
                w.line(source);
                w.blank();
            }
        }
    }
}

pub(super) fn copy_name(slots: &[usize]) -> String {
    let mut name = String::from("__metaCopy");
    for i in slots {
        name.push_str(&format!("_{i}"));
    }
    name
}

impl Generator<'_> {
    pub(super) fn validate_signatures(&mut self) -> Result<()> {
        let mut signatures = BTreeSet::new();
        for f in self.module.functions().filter(|f| !f.meta.trusted) {
            let name = if f.is_init() {
                "init".to_owned()
            } else {
                let base = original(self.module, f);
                let raw = native_name(&base.meta, &base.id.name);
                ident(raw.split('(').next().unwrap())
            };
            // Canonicalize generic parameter names before comparing host types.
            self.aliases.extend(
                f.generics
                    .iter()
                    .enumerate()
                    .map(|(i, n)| (n.clone(), format!("__T{i}"))),
            );
            let bounds = f
                .type_params
                .iter()
                .map(|t| {
                    let mut constraints = self
                        .module
                        .bounds(*t)
                        .iter()
                        .map(|b| self.ty(b))
                        .collect::<Vec<_>>();
                    constraints.sort();
                    constraints
                })
                .collect::<Vec<_>>();
            let params = f.params.iter().map(|p| self.ty(&p.ty)).collect::<Vec<_>>();
            self.aliases.clear();
            if !signatures.insert((
                &f.id.owner,
                name.clone(),
                f.meta.is_static,
                f.is_async,
                bounds,
                self.labels(f),
                params,
            )) {
                return Err(f.name.span.error(format!(
                    "overloads have the same Swift signature for '{name}'"
                )));
            }
        }
        Ok(())
    }

    pub(super) fn is_helper(&self, f: &Function) -> bool {
        f.meta.trusted
            && f.emitted()
            && f.id.owner.as_ref().map_or(!f.meta.exported, |n| {
                self.module.types[n].meta.intrinsic.is_some()
            })
    }

    pub(super) fn reference(&mut self, f: &Function) {
        if self.is_helper(f) {
            self.features.helpers.insert(f.id.clone());
        }
    }

    // Extensions name Swift's own generic parameters. Render the library
    // body with those names and a private method distinct from native APIs.
    fn helper_receiver(&mut self, owner: &Nominal) -> String {
        use Intrinsic::*;
        let (name, params): (&str, &[&str]) = match owner.meta.intrinsic {
            Some(List) => ("Swift.Array", &["Element"]),
            Some(Set) => ("Swift.Set", &["Element"]),
            Some(Map) => ("Swift.Dictionary", &["Key", "Value"]),
            Some(MutableList | MutableMap | MutableSet) => {
                self.features.active.insert(owner.meta.intrinsic.unwrap());
                return self.type_name(&owner.name.text);
            }
            None => return self.type_name(&owner.name.text),
            _ => return self.ty(&owner.ty).to_string(),
        };
        self.aliases.extend(
            owner
                .generics
                .iter()
                .cloned()
                .zip(params.iter().map(|n| n.to_string())),
        );
        name.to_owned()
    }

    pub(super) fn support(&mut self, w: &mut Writer) {
        use Intrinsic::*;
        self.native_extensions(w);
        let mut emitted = BTreeSet::new();
        while let Some(id) = self.features.helpers.pop_first() {
            if !emitted.insert(id.clone()) {
                continue;
            }
            if let Some(n) = &id.owner {
                w.open(format!(
                    "extension {}",
                    self.helper_receiver(&self.module.types[n])
                ));
            }
            self.function(self.module.function(&id), w);
            if id.owner.is_some() {
                w.close();
                self.aliases.clear();
            }
            w.blank();
        }
        self.copy_methods(w);
        let active = &mut self.features.active;
        // A broad host constraint admits every imported family. A narrow
        // ListLike parameter does not require map or set support.
        if (active.contains(&Traversable) || active.contains(&Collection))
            && self
                .module
                .types
                .values()
                .any(|t| t.meta.intrinsic == Some(Collection))
        {
            active.extend([ListLike, MapLike, SetLike]);
        }
        if active.contains(&Traversable) {
            active.insert(Iterable);
        }
        for (read, storage) in [
            (ListLike, MutableList),
            (MapLike, MutableMap),
            (SetLike, MutableSet),
        ] {
            if active.contains(&read) {
                active.insert(storage);
            }
        }
        let mut emitted = BTreeSet::new();
        while let Some(data) = self.module.types.values().find(|t| {
            t.kind == Kind::Interface
                && t.meta.intrinsic.is_some_and(|id| {
                    id != MapKey && self.features.active.contains(&id) && !emitted.contains(&id)
                })
        }) {
            emitted.insert(data.meta.intrinsic.unwrap());
            self.interface(data, w);
            w.close();
            w.blank();
            self.aliases.clear();
        }
        self.scalar_witnesses(w);
    }

    // Native members with bodies belong to the Meta module. Swift extensions
    // keep both their receiver and their public labels intact.
    fn native_extensions(&mut self, w: &mut Writer) {
        for data in self.module.types.values().filter(|t| t.meta.host) {
            let methods = data
                .methods
                .values()
                .filter(|f| f.emitted() && !f.is_init())
                .collect::<Vec<_>>();
            if methods.is_empty() && data.interfaces.is_empty() {
                continue;
            }
            let mut header = format!("extension {}", self.type_name(&data.name.text));
            if !data.interfaces.is_empty() {
                let parents = data
                    .interfaces
                    .iter()
                    .map(|t| self.conformance(*t))
                    .collect::<Vec<_>>();
                header.push_str(&format!(": {}", parents.join(", ")));
            }
            w.open(header);
            for (key, item) in &data.associated {
                w.line(format!(
                    "public typealias {} = {}",
                    ident(key),
                    self.ty(&item.ty)
                ));
            }
            let mut defined = BTreeSet::new();
            for view in self.module.interfaces(&data.ty) {
                let source = &self.module.types[self.module.name(view)];
                for (name, arg) in self
                    .associated(source)
                    .iter()
                    .zip(self.module.args(view).iter())
                {
                    if defined.insert(name.clone()) {
                        w.line(format!("public typealias {name} = {}", self.ty(arg)));
                    }
                }
            }
            for f in methods {
                self.function(f, w);
            }
            w.close();
            w.blank();
        }
    }

    // Swift's ordinary Numeric operations can trap on overflow. Only expose
    // the Meta protocols that occur in signatures, with exact Meta witnesses.
    fn scalar_witnesses(&mut self, w: &mut Writer) {
        for data in self.module.types.values().filter(|t| {
            t.meta.intrinsic.is_some_and(|id| {
                id.primitive().is_some()
                    || matches!(id, Intrinsic::StringIndex | Intrinsic::UnicodeScalar)
            })
        }) {
            let mut protocols = Vec::new();
            let mut witnesses = BTreeSet::new();
            for view in self.module.interfaces(&data.ty) {
                let source = &self.module.types[self.module.name(view)];
                if !matches!(source.meta.intrinsic, Some(id) if id != Intrinsic::MapKey && id != Intrinsic::Traversable && self.features.active.contains(&id))
                {
                    continue;
                }
                protocols.push(self.type_name(&source.name.text));
                let subst = self.module.member_subst(view, data.ty);
                for req in source.methods.values() {
                    if let Some(found) = self.module.implementation(data, req, &subst) {
                        witnesses.insert(found.id.clone());
                    }
                }
            }
            if protocols.is_empty() {
                continue;
            }
            w.open(format!(
                "extension {}: {}",
                self.ty(&data.ty),
                protocols.join(", ")
            ));
            for id in witnesses {
                let f = self.module.function(&id);
                let Some(op) = f.meta.intrinsic else { continue };
                // Both Swift and Meta use nearest, ties away from zero.
                if op == Intrinsic::Rounded {
                    continue;
                }
                let values = f
                    .params
                    .iter()
                    .map(|p| ident(&p.name.text))
                    .collect::<Vec<_>>();
                let body = self.operation(op, data.ty, "self", &values, f.result, false);
                w.open(self.named_signature(f, &ident(&f.name.text), "public ", false));
                w.line(format!("return {body}"));
                w.close();
            }
            w.close();
            w.blank();
        }
    }

    // Each used replacement order gets a typed method. Swift evaluates its
    // arguments once left-to-right. The private init bypasses user init bodies.
    fn copy_methods(&mut self, w: &mut Writer) {
        for (name, variants) in std::mem::take(&mut self.features.copies) {
            let data = &self.module.types[&name];
            w.open(format!("extension {}", ident(&name)));
            let params = data
                .fields
                .iter()
                .enumerate()
                .map(|(i, f)| format!("_ p{i}: {}", self.parameter_type(&f.ty)))
                .collect::<Vec<_>>();
            let mut args = vec!["__metaCopy: Void".to_owned()];
            args.extend(params);
            w.open(format!("private init({})", args.join(", ")));
            for (i, field) in data.fields.iter().enumerate() {
                w.line(format!("self.{} = p{i}", ident(&field.name.text)));
            }
            w.close();
            for slots in variants {
                let params = slots
                    .iter()
                    .map(|&i| format!("_ p{i}: {}", self.parameter_type(&data.fields[i].ty)))
                    .collect::<Vec<_>>();
                w.open(format!(
                    "fileprivate func {}({}) -> Self",
                    copy_name(&slots),
                    params.join(", ")
                ));
                let mut args = vec!["__metaCopy: ()".to_owned()];
                for (i, field) in data.fields.iter().enumerate() {
                    args.push(if slots.contains(&i) {
                        format!("p{i}")
                    } else {
                        format!("self.{}", ident(&field.name.text))
                    });
                }
                w.line(format!("return Self({})", args.join(", ")));
                w.close();
            }
            w.close();
            w.blank();
        }
    }
}
