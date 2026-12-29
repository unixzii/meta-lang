//! Representation-specific operations selected by resolved declaration ID.
use super::*;

// Dictionary.Element is already a (key, value) tuple. Use it directly
// when the loop variable occurs exclusively as a field receiver. Be
// conservative around closures and inlined scopes, which own nested nodes.
fn projected_entry(pool: &ExprPool, name: LocalId) -> bool {
    let mut reads = 0;
    let mut projections = 0;
    for expr in pool.nodes.as_slice() {
        match expr.node {
            Node::Closure(_) | Node::Scope(..) => return false,
            Node::Local(id) if id == name => reads += 1,
            Node::Field { receiver, .. } if matches!(pool.nodes[receiver].node, Node::Local(id) if id == name) => {
                projections += 1
            }
            _ => {}
        }
    }
    reads == projections
}

impl Generator<'_> {
    pub(super) fn convert(&mut self, how: Conversion, from: Ty, to: Ty, value: &str) -> String {
        let to = self.module.tcx.required(to);
        let ty = self.ty(&to);
        match how {
            Conversion::Cast if from == to => value.to_owned(),
            Conversion::Cast if from.integer() && to.integer() => {
                format!("{ty}(truncatingIfNeeded: {value})")
            }
            Conversion::Cast => format!("{ty}({value})"),
            Conversion::Exact => format!("{ty}(exactly: {value})"),
            Conversion::Truncating if from.floating() => {
                format!("{ty}(exactly: {value}.rounded(.towardZero))")
            }
            Conversion::Truncating => format!("{ty}(exactly: {value})"),
            Conversion::Clamping if from.floating() => {
                self.features.clamp = true;
                format!("__metaClamp({value}, to: {ty}.self)")
            }
            Conversion::Clamping => format!("{ty}(clamping: {value})"),
        }
    }

    pub(super) fn negate(&mut self, ty: Ty, value: &str) -> String {
        if ty.integer() {
            format!("({}(0) &- {value})", self.ty(&ty))
        } else {
            format!("(-{value})")
        }
    }

    pub(super) fn operation(
        &mut self,
        op: Intrinsic,
        ty: Ty,
        r: &str,
        args: &[String],
        result: Ty,
        array: bool,
    ) -> String {
        use Intrinsic::*;
        let mutable = !array
            && matches!(
                self.module.intrinsic(ty),
                Some(MutableList | MutableMap | MutableSet)
            );
        let values = args.join(", ");
        let arg = || &args[0];
        match op {
            ListNew => format!("([{values}] as {})", self.ty(&result)),
            MutableListNew | MutableSetNew | SetNew => format!("{}([{values}])", self.ty(&result)),
            MapNew | MutableMapNew => format!("{}()", self.ty(&result)),
            ListSize | MapSize | SetSize if mutable => format!("{r}.size"),
            ListSize | MapSize | SetSize => format!("Int32({r}.count)"),
            ListIsEmpty | MapIsEmpty | SetIsEmpty | TextIsEmpty => format!("{r}.isEmpty"),
            ListGet if mutable => format!("{r}.get({values})"),
            ListGet => format!("{r}[Int({values})]"),
            ListGetOrNull | MapGet => {
                let read = if mutable {
                    let method = if op == ListGetOrNull {
                        "getOrNull"
                    } else {
                        "get"
                    };
                    format!("{r}.{method}({values})")
                } else if op == ListGetOrNull {
                    self.features.list_lookup = true;
                    format!("__metaGet({r}, {values})")
                } else {
                    self.features.optional = true;
                    format!("{r}[{values}].flatMap(__metaLift)")
                };
                if matches!(
                    self.module.kind(*self.module.args(ty).last().unwrap()),
                    TyKind::Optional(_)
                ) {
                    format!("({read} ?? nil)")
                } else {
                    read
                }
            }
            // Keep Meta's index-before-value evaluation order.
            ListSet if array => {
                self.features.list_set = true;
                format!("__metaSet(&{r}, {values})")
            }
            ListInsert if array => {
                self.features.list_insert = true;
                format!("__metaInsert(&{r}, {values})")
            }
            ListAppend if array => format!("{r}.append({values})"),
            ListRemoveAt if array => format!("{r}.remove(at: Int({values}))"),
            ListClear if array => format!("{r}.removeAll()"),
            ToList if array => r.to_owned(),
            ListSet | MapSet => format!("{r}.set({values})"),
            ListAppend | SetAdd => format!("{r}.add({values})"),
            ListInsert => format!("{r}.insert({values})"),
            ListRemoveAt => format!("{r}.removeAt({values})"),
            ListClear | MapClear | SetClear => format!("{r}.clear()"),
            MapRemove | SetRemove => format!("{r}.remove({values})"),
            MapContainsKey if mutable => format!("{r}.containsKey({values})"),
            MapContainsKey => format!("({r}.index(forKey: {values}) != nil)"),
            MapEntries => {
                let storage = if mutable { ".items" } else { "" };
                format!("{r}{storage}.map({{ MapEntry(key: $0.key, value: $0.value) }})")
            }
            SetContains => format!("{r}.contains({values})"),
            ToList | ToMap | ToSet => format!("{r}.items"),
            ToMutableList | ToMutableMap | ToMutableSet => format!("{}({r})", self.ty(&result)),
            Equals => self.binary(Binary::Eq, &ty, r, arg()),
            LessThan => self.binary(Binary::Lt, &ty, r, arg()),
            GreaterThan => self.binary(Binary::Gt, &ty, r, arg()),
            GreaterEqual => self.binary(Binary::Ge, &ty, r, arg()),
            LessEqual => self.binary(Binary::Le, &ty, r, arg()),
            Add | TextAdd => self.binary(Binary::Add, &ty, r, arg()),
            Subtract => self.binary(Binary::Sub, &ty, r, arg()),
            Multiply => self.binary(Binary::Mul, &ty, r, arg()),
            Divide => self.binary(Binary::Div, &ty, r, arg()),
            Remainder => self.binary(Binary::Rem, &ty, r, arg()),
            Negate => self.negate(ty, r),
            Abs if ty.integer() => format!("{}(truncatingIfNeeded: {r}.magnitude)", self.ty(&ty)),
            Abs => format!("Swift.abs({r})"),
            MinValue if ty.floating() => format!("(-{r}.greatestFiniteMagnitude)"),
            MaxValue if ty.floating() => format!("{r}.greatestFiniteMagnitude"),
            MinValue => format!("{r}.min"),
            MaxValue => format!("{r}.max"),
            IsNaN => format!("{r}.isNaN"),
            IsFinite => format!("{r}.isFinite"),
            Rounded => format!("{r}.rounded(.toNearestOrAwayFromZero)"),
            Floor => format!("{r}.rounded(.down)"),
            Ceil => format!("{r}.rounded(.up)"),
            ScalarCount => format!("Int32({r}.unicodeScalars.count)"),
            Utf8Count => format!("Int32({r}.utf8.count)"),
            StartsWith => format!("{r}.utf8.starts(with: {values}.utf8)"),
            EndsWith => format!("{r}.utf8.reversed().starts(with: {values}.utf8.reversed())"),
            Contains | SliceScalars => {
                self.features.text = true;
                let name = if op == Contains { "Contains" } else { "Slice" };
                format!("__meta{name}({r}, {values})")
            }
            StartIndex => format!("{r}.unicodeScalars.startIndex"),
            EndIndex => format!("{r}.unicodeScalars.endIndex"),
            IndexAfter => format!("{r}.unicodeScalars.index(after: {values})"),
            IndexBefore => format!("{r}.unicodeScalars.index(before: {values})"),
            ScalarAt => format!("{r}.unicodeScalars[{values}]"),
            Slice => format!("String({r}.unicodeScalars[{}..<{}])", args[0], args[1]),
            ScalarValue => format!("Int32({r}.value)"),
            ScalarString => format!("String({r})"),
            _ => unreachable!("representation ID used as an operation: {op:?}"),
        }
    }

    pub(super) fn for_each(
        &mut self,
        w: &mut Writer,
        pool: &ExprPool,
        source: &Expr,
        name: LocalId,
        body: &Block,
        plan: &Iteration,
    ) {
        use Intrinsic::*;
        let array = self.array(source);
        let source = self.expr(pool, source);
        let item = ident(&name.name(self.module));
        match plan {
            Iteration::Intrinsic(kind) => {
                let storage = match kind {
                    MutableList if array => "",
                    MutableList | MutableMap | MutableSet => ".items",
                    Text => ".unicodeScalars",
                    _ => "",
                };
                if matches!(kind, Map | MutableMap) && !projected_entry(pool, name) {
                    w.open(format!("for (__metaKey, __metaValue) in {source}{storage}"));
                    w.line(format!(
                        "let {item} = MapEntry(key: __metaKey, value: __metaValue)"
                    ));
                } else {
                    w.open(format!("for {item} in {source}{storage}"));
                }
            }
            Iteration::Iterator {
                iterator,
                has_next,
                next,
            } => {
                let method = |id| self.function_name(self.module.function(id));
                w.open("do");
                w.line(format!(
                    "let __metaCursor = {source}.{}()",
                    method(iterator)
                ));
                w.open(format!("while __metaCursor.{}()", method(has_next)));
                w.line(format!("let {item} = __metaCursor.{}()", method(next)));
            }
            Iteration::Generic(_) => {
                w.open("do");
                w.line(format!("var __metaCursor = {source}.__metaIterator()"));
                w.open(format!("while let {item} = __metaCursor.next()"));
            }
        }
        w.line(format!("_ = {item}"));
        self.block(pool, body, w);
        w.close();
        if !matches!(plan, Iteration::Intrinsic(_)) {
            w.close();
        }
    }

    // Stabilize receiver and key before reading the old value. The RHS can
    // call back into the same object, so no exclusive Swift borrow may span it.
    pub(super) fn assign(
        &mut self,
        w: &mut Writer,
        pool: &ExprPool,
        lhs: &Expr,
        op: Option<Binary>,
        rhs: &Expr,
    ) {
        let rhs = self.expr(pool, rhs);
        let Some(op) = op else {
            let place = if let Node::Field {
                receiver,
                owner,
                name,
            } = lhs.node
            {
                let field = self.module.types[&self.module.symbols[owner]]
                    .field(&self.module.symbols[name])
                    .unwrap();
                let r = self.expr(pool, &pool.nodes[receiver]);
                self.field(field, &r)
            } else {
                self.expr(pool, lhs)
            };
            w.line(format!("{place} = {rhs}"));
            return;
        };
        w.open("do");
        let place = match &lhs.node {
            Node::Call {
                receiver: Some(r),
                target: Target::Index(pair),
                args,
                ..
            } => {
                let receiver = self.expr(pool, &pool.nodes[*r]);
                let key = self.expr(pool, &pool.nodes[*args][0]);
                if self.array(&pool.nodes[*r]) {
                    w.line(format!("let __metaKey = Int({key})"));
                    w.line(format!("let __metaOld = {receiver}[__metaKey]"));
                    let value = self.binary(op, &lhs.ty, "__metaOld", &rhs);
                    w.line(format!("{receiver}[__metaKey] = {value}"));
                    w.close();
                    return;
                }
                let get = self.module.function(&pair.get);
                let set = self.module.function(&pair.set);
                w.line(format!("let __metaBase = {receiver}"));
                w.line(format!("let __metaKey = {key}"));
                let read_key = labeled(&self.labels(get)[0], "__metaKey".into());
                w.line(format!(
                    "let __metaOld = __metaBase.{}({read_key})",
                    self.function_name(get)
                ));
                let value = self.binary(op, &lhs.ty, "__metaOld", &rhs);
                let labels = self.labels(set);
                let write_key = labeled(&labels[0], "__metaKey".into());
                let value = labeled(&labels[1], value);
                w.line(format!(
                    "__metaBase.{}({write_key}, {value})",
                    self.function_name(set)
                ));
                w.close();
                return;
            }
            Node::Field {
                receiver,
                owner,
                name,
            } => {
                let field = self.module.types[&self.module.symbols[*owner]]
                    .field(&self.module.symbols[*name])
                    .unwrap();
                w.line(format!(
                    "let __metaBase = {}",
                    self.expr(pool, &pool.nodes[*receiver])
                ));
                self.field(field, "__metaBase")
            }
            _ => self.expr(pool, lhs),
        };
        let value = self.binary(op, &lhs.ty, &place, &rhs);
        w.line(format!("{place} = {value}"));
        w.close();
    }
}
