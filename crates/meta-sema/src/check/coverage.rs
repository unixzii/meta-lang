//! Pattern usefulness. A new row is reachable when some matching value is
//! absent from all previous rows. Querying with a wildcard checks exhaustiveness.
use meta_ir::*;
use meta_syntax::Id;

type Cell<'a> = Option<&'a Pattern>;
type Row<'a> = Vec<Cell<'a>>;

pub(super) fn missing(
    module: &Module,
    pool: &ExprPool,
    ty: Ty,
    covered: &[Id<Pattern>],
    candidate: Option<Id<Pattern>>,
) -> Option<String> {
    let rows = covered
        .iter()
        .map(|&id| vec![Some(&pool.patterns[id])])
        .collect::<Vec<_>>();
    let query = [candidate.map(|id| &pool.patterns[id])];
    Matrix { module, pool }
        .witness(&rows, &query, &[ty])
        .map(|mut result| result.remove(0))
}

struct Matrix<'a> {
    module: &'a Module,
    pool: &'a ExprPool,
}

fn test(cell: Cell<'_>) -> Option<&Test> {
    match &cell?.kind {
        PatternKind::Test(test, _) => Some(test),
        _ => None,
    }
}

impl<'a> Matrix<'a> {
    // Keep only rows compatible with this constructor, replacing the first
    // column by its payloads. Wildcards match every payload combination.
    fn specialize(&self, row: &[Cell<'a>], head: &Test, arity: usize) -> Option<Row<'a>> {
        let mut result = Vec::new();
        if let Some(Pattern {
            kind: PatternKind::Test(other, children),
            ..
        }) = row[0]
        {
            if other != head {
                return None;
            }
            result.extend(self.pool.patterns[*children].iter().map(Some));
        } else {
            result.resize(arity, None);
        }
        result.extend_from_slice(&row[1..]);
        Some(result)
    }

    fn witness(&self, rows: &[Row<'a>], query: &[Cell<'a>], types: &[Ty]) -> Option<Vec<String>> {
        let Some((&ty, rest)) = types.split_first() else {
            return rows.is_empty().then(Vec::new);
        };
        if rows
            .iter()
            .any(|row| row.iter().all(|&cell| test(cell).is_none()))
        {
            return None;
        }
        // Discard unconstrained columns together. A wide tuple of bindings
        // should not need a recursion frame and a copied matrix per field.
        if types.len() > 1 {
            let skip = (0..types.len())
                .take_while(|&i| {
                    rows.iter().all(|r| match test(r[i]) {
                        None => true,
                        Some(head) if Some(head) == test(query[i]) => {
                            matches!(r[i], Some(Pattern {kind: PatternKind::Test(_, children), ..})
                            if self.pool.patterns[*children].is_empty())
                        }
                        _ => false,
                    })
                })
                .count();
            if skip > 0 {
                let suffix = rows
                    .iter()
                    .map(|row| row[skip..].to_vec())
                    .collect::<Vec<_>>();
                let tail = self.witness(&suffix, &query[skip..], &types[skip..])?;
                let mut result = vec!["_".to_string(); skip];
                result.extend(tail);
                return Some(result);
            }
        }
        let heads = if let Some(head) = test(query[0]) {
            vec![head.clone()]
        } else {
            let all = match self.module.kind(ty) {
                TyKind::Bool => vec![Test::Bool(false), Test::Bool(true)],
                TyKind::I8 => (-128..=127).map(Test::Int).collect(),
                TyKind::U8 => (0..=i128::from(u8::MAX)).map(Test::Int).collect(),
                TyKind::Optional(_) => vec![Test::Null, Test::Present],
                TyKind::Named(n, _) if self.module.types[n].kind == Kind::Enum => {
                    (0..self.module.types[n].cases.len())
                        .map(Test::Case)
                        .collect::<Vec<_>>()
                }
                _ => vec![],
            };
            // An absent constructor is covered only by wildcard rows. If those
            // cover the tail, they cover it for every constructor as well.
            let absent = all
                .iter()
                .find(|h| !rows.iter().any(|r| test(r[0]) == Some(h)));
            if all.is_empty() || absent.is_some() {
                let defaults = rows
                    .iter()
                    .filter(|r| test(r[0]).is_none())
                    .map(|r| r[1..].to_vec())
                    .collect::<Vec<_>>();
                let mut tail = self.witness(&defaults, &query[1..], rest)?;
                tail.insert(
                    0,
                    absent.map_or_else(|| "_".into(), |h| self.describe(ty, h, &[])),
                );
                return Some(tail);
            }
            all
        };
        for head in heads {
            let mut next = match head {
                Test::Case(index) => self.module.payload_types(ty, index),
                Test::Present => vec![self.module.tcx.required(ty)],
                _ => Vec::new(),
            };
            let arity = next.len();
            next.extend_from_slice(rest);
            let branch = rows
                .iter()
                .filter_map(|r| self.specialize(r, &head, arity))
                .collect::<Vec<_>>();
            let specialized = self.specialize(query, &head, arity).unwrap();
            if let Some(mut values) = self.witness(&branch, &specialized, &next) {
                let label = self.describe(ty, &head, &values[..arity]);
                values.splice(..arity, [label]);
                return Some(values);
            }
        }
        None
    }

    fn describe(&self, ty: Ty, head: &Test, fields: &[String]) -> String {
        let index = match head {
            Test::Case(index) => index,
            Test::Bool(v) => return v.to_string(),
            Test::Int(v) => return v.to_string(),
            Test::Text(s) => return format!("{s:?}"),
            Test::Null => return "null".into(),
            Test::Present => {
                return fields
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "a non-null value".into());
            }
        };
        let name = &self.module.types[self.module.name(ty)].cases[*index]
            .name
            .text;
        if fields.is_empty() {
            format!(".{name}")
        } else {
            format!(".{name}({})", fields.join(", "))
        }
    }
}
