use crate::ast::*;
use crate::lexer::{Token, TokenKind as K, lex};
use crate::{Interner, ListId, Result, Span};

/// Parse a single source file for one registered target.
pub fn parse(file: usize, source: &str, target: &str) -> Result<Module> {
    let mut module = Module::default();
    parse_into(&mut module, file, source, target)?;
    Ok(module)
}

/// All files in a compilation unit share one symbol namespace.
pub fn parse_into(module: &mut Module, file: usize, source: &str, target: &str) -> Result<()> {
    let (tokens, literals) = lex(file, source, target)?;
    Parser {
        tree: Tree::default(),
        pending_stmts: Vec::new(),
        pending_args: Vec::new(),
        symbols: &mut module.symbols,
        tokens,
        literals,
        pos: 0,
        source,
        depth: 0,
        trailing: true,
    }
    .module(&mut module.imports, &mut module.items)
}

/// Only the compiler's embedded modules can declare representations.
pub fn parse_library(module: &mut Module, file: usize, source: &str, target: &str) -> Result<()> {
    let first = module.items.len();
    parse_into(module, file, source, target)?;
    for decl in &mut module.items[first..] {
        decl.item.modifiers.trusted = true;
        if let ItemKind::Nominal(data) = &mut decl.item.kind {
            for field in &mut data.fields {
                field.modifiers.trusted = true;
            }
            for method in &mut data.methods {
                method.modifiers.trusted = true;
            }
        }
    }
    Ok(())
}

struct Parser<'a> {
    tree: Tree,
    pending_stmts: Vec<Stmt>,
    pending_args: Vec<Argument>,
    symbols: &'a mut Interner,
    tokens: Vec<Token>,
    literals: Vec<String>,
    pos: usize,
    source: &'a str,
    depth: usize,
    trailing: bool,
}

impl Parser<'_> {
    fn text(&self, token: Token) -> &str {
        if token.kind == K::String {
            &self.literals[token.literal as usize]
        } else {
            &self.source[token.span.start as usize..token.span.end as usize]
        }
    }

    fn current(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn at(&self, kind: K) -> bool {
        self.current().kind == kind
    }

    fn eat(&mut self, kind: K) -> bool {
        if !self.at(kind) {
            return false;
        }
        self.pos += 1;
        true
    }

    fn expect(&mut self, kind: K) -> Result<()> {
        if self.eat(kind) {
            return Ok(());
        }
        Err(self.current().span.error(format!(
            "expected '{}', found '{}'",
            kind.spelling(),
            self.current().kind.spelling()
        )))
    }

    fn ident(&mut self) -> Result<Ident> {
        self.expect(K::Ident)?;
        Ok(self.previous_ident())
    }

    fn binding_name(&mut self) -> Result<Ident> {
        if self.eat(K::This) {
            Ok(self.previous_ident())
        } else {
            self.ident()
        }
    }

    fn previous_ident(&mut self) -> Ident {
        let span = self.tokens[self.pos - 1].span;
        Ident {
            symbol: self
                .symbols
                .intern(&self.source[span.start as usize..span.end as usize]),
            span,
        }
    }
    fn spelling(&self) -> Spelling {
        let t = &self.tokens[self.pos - 1];
        Spelling {
            text: self.text(*t).to_owned(),
            span: t.span,
        }
    }

    fn end(&self) -> Span {
        self.tokens[self.pos - 1].span
    }

    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth >= 64 {
            return Err(self.current().span.error("syntax nesting limit exceeded"));
        }
        self.depth += 1;
        let result = parse(self);
        self.depth -= 1;
        result
    }

    fn list<T>(&mut self, end: K, parse: impl Fn(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let mut result = Vec::new();
        while !self.at(end) {
            result.push(parse(self)?);
            if !self.eat(K::Comma) {
                break;
            }
        }
        self.expect(end)?;
        Ok(result)
    }

    fn module(&mut self, imports: &mut Vec<Spelling>, items: &mut Vec<Declaration>) -> Result<()> {
        while !self.at(K::Eof) {
            if self.eat(K::Import) {
                if !self.eat(K::String) {
                    self.expect(K::Ident)?;
                }
                imports.push(self.spelling());
            } else {
                let modifiers = self.modifiers()?;
                let kind = self.current().kind;
                let item = match kind {
                    K::Func => self.function(modifiers, false)?,
                    K::Data | K::Class | K::Interface | K::Enum => {
                        self.pos += 1;
                        if kind == K::Data {
                            self.expect(K::Class)?;
                        }
                        let name = self.ident()?;
                        let generics = self.generics()?;
                        let kind = if kind == K::Enum {
                            self.expect(K::LBrace)?;
                            let mut cases = Vec::new();
                            while !self.eat(K::RBrace) {
                                self.expect(K::Case)?;
                                cases.push(self.enum_case()?);
                                while self.eat(K::Comma) {
                                    cases.push(self.enum_case()?);
                                }
                                self.eat(K::Semi);
                            }
                            ItemKind::Enum(cases)
                        } else {
                            ItemKind::Nominal(self.nominal(
                                kind,
                                modifiers.inactive_native
                                    || modifiers.attributes.iter().any(|a| a.name.text == "native"),
                            )?)
                        };
                        Item {
                            name,
                            modifiers,
                            generics,
                            kind,
                        }
                    }
                    _ => return Err(self.current().span.error("expected a declaration")),
                };
                items.push(Declaration {
                    item,
                    tree: std::mem::take(&mut self.tree),
                });
            }
            self.eat(K::Semi);
        }
        Ok(())
    }

    fn label(&mut self) -> Result<Option<Ident>> {
        if self.at(K::Ident) && self.tokens[self.pos + 1].kind == K::Colon {
            let label = self.ident()?;
            self.pos += 1;
            Ok(Some(label))
        } else {
            Ok(None)
        }
    }

    fn enum_case(&mut self) -> Result<EnumCase> {
        let name = self.ident()?;
        let fields = if self.eat(K::LParen) {
            if self.at(K::RParen) {
                return Err(name
                    .span
                    .error("omit parentheses for a case without associated values"));
            }
            self.list(K::RParen, |p| Ok((p.label()?, p.ty()?)))?
        } else {
            Vec::new()
        };
        Ok(EnumCase { name, fields })
    }

    fn modifiers(&mut self) -> Result<Modifiers> {
        let mut result = Modifiers::default();
        loop {
            let token = self.current();
            let duplicate = match token.kind {
                K::At => {
                    self.pos += 1;
                    let name = self.ident()?;
                    self.expect(K::LParen)?;
                    if &self.symbols[name.symbol] == "requires" {
                        return Err(name.span.error(
                            "@requires was removed; declare an interface bound such as K: MapKey",
                        ));
                    }
                    self.expect(K::String)?;
                    let value = self.spelling();
                    let mut options = Vec::new();
                    while self.eat(K::Comma) && !self.at(K::RParen) {
                        let key = self.ident()?;
                        self.expect(K::Colon)?;
                        if !self.eat(K::String) {
                            self.expect(K::Ident)?;
                        }
                        options.push((key.spelling(self.symbols), self.spelling()));
                    }
                    self.expect(K::RParen)?;
                    result.attributes.push(Attribute {
                        name: name.spelling(self.symbols),
                        value,
                        options,
                    });
                    continue;
                }
                K::Export => std::mem::replace(&mut result.export, true),
                K::InactiveNative => {
                    result.inactive_native = true;
                    false
                }
                K::Async => std::mem::replace(&mut result.is_async, true),
                K::Static => std::mem::replace(&mut result.is_static, true),
                K::Inline => std::mem::replace(&mut result.inline, true),
                K::Open => std::mem::replace(&mut result.open, true),
                K::Override => std::mem::replace(&mut result.overriding, true),
                K::Private | K::Protected => {
                    let access = if token.kind == K::Private {
                        Access::Private
                    } else {
                        Access::Protected
                    };
                    std::mem::replace(&mut result.access, access) != Access::Public
                }
                _ => break,
            };
            if duplicate {
                return Err(token.span.error("duplicate or conflicting modifier"));
            }
            self.pos += 1;
        }
        Ok(result)
    }

    fn generics(&mut self) -> Result<Vec<TypeParameter>> {
        if !self.eat(K::Lt) {
            return Ok(Vec::new());
        }
        if self.at(K::Gt) {
            return Err(self.current().span.error("expected a type parameter"));
        }
        self.list(K::Gt, |p| {
            let name = p.ident()?;
            Ok(TypeParameter {
                name,
                bounds: p.bounds()?,
            })
        })
    }

    fn bounds(&mut self) -> Result<Vec<Type>> {
        let mut bounds = Vec::new();
        if self.eat(K::Colon) {
            loop {
                bounds.push(self.ty()?);
                if !self.eat(K::Amp) {
                    break;
                }
            }
        }
        Ok(bounds)
    }

    fn ty(&mut self) -> Result<Type> {
        let span = self.current().span;
        let is_async = self.eat(K::Async);
        if self.eat(K::LParen) {
            return self.nested(|p| {
                let mut args = p.list(K::RParen, Self::ty)?;
                if p.eat(K::Arrow) {
                    args.push(p.ty()?);
                    let name = Ident {
                        symbol: p.symbols.intern(FUNCTION_TYPE),
                        span,
                    };
                    return Ok(Type {
                        is_async,
                        name,
                        args,
                        members: Vec::new(),
                        optional: false,
                    });
                }
                if is_async || args.len() != 1 {
                    return Err(span.error("expected a function result after '->'"));
                }
                let mut ty = args.pop().unwrap();
                ty.optional |= p.eat(K::Question);
                Ok(ty)
            });
        }
        if is_async {
            return Err(span.error("async requires a function type"));
        }
        let name = self.ident()?;
        let args = if self.eat(K::Lt) {
            self.nested(Self::type_args)?
        } else {
            Vec::new()
        };
        let mut members = Vec::new();
        while self.eat(K::Dot) {
            members.push(self.ident()?);
        }
        Ok(Type {
            is_async,
            name,
            args,
            members,
            optional: self.eat(K::Question),
        })
    }

    fn type_args(&mut self) -> Result<Vec<Type>> {
        if self.at(K::Gt) {
            return Err(self.current().span.error("expected a type argument"));
        }
        self.list(K::Gt, Self::ty)
    }

    fn nominal(&mut self, keyword: K, native: bool) -> Result<Nominal> {
        let kind = match keyword {
            K::Class => Kind::Class,
            K::Interface => Kind::Interface,
            _ => Kind::Data,
        };
        let mut bases = Vec::new();
        if self.eat(K::Colon) {
            bases.push(self.ty()?);
            while self.eat(K::Comma) {
                bases.push(self.ty()?);
            }
        }
        let mut fields = Vec::new();
        let mut methods = Vec::new();
        let mut associated = Vec::new();
        if !native || self.at(K::LBrace) {
            self.expect(K::LBrace)?;
            while !self.eat(K::RBrace) {
                if self.eat(K::Type) {
                    let name = self.ident()?;
                    let (ty, bounds) = if kind == Kind::Interface {
                        (None, self.bounds()?)
                    } else {
                        self.expect(K::Assign)?;
                        (Some(self.ty()?), Vec::new())
                    };
                    associated.push(Associated { name, ty, bounds });
                    self.eat(K::Semi);
                    continue;
                }
                let modifiers = self.modifiers()?;
                if self.at(K::Func) || self.at(K::Init) {
                    methods.push(self.function(modifiers, true)?);
                } else {
                    let mutable = self.eat(K::Var);
                    if !mutable {
                        self.expect(K::Let)?;
                    }
                    let name = self.ident()?;
                    self.expect(K::Colon)?;
                    let ty = self.ty()?;
                    if self.at(K::LBrace) {
                        if mutable {
                            return Err(name.span.error("a computed property must be read-only"));
                        }
                        methods.push(Item {
                            name,
                            modifiers: Modifiers {
                                getter: true,
                                ..modifiers
                            },
                            generics: Vec::new(),
                            kind: ItemKind::Function(Function {
                                initializer: false,
                                variadic: false,
                                params: Vec::new(),
                                result: Some(ty),
                                super_args: None,
                                body: Some(self.block()?),
                            }),
                        });
                        self.eat(K::Semi);
                        continue;
                    }
                    let initial = if self.eat(K::Assign) {
                        Some(self.expr()?)
                    } else {
                        None
                    };
                    fields.push(Field {
                        name,
                        modifiers,
                        mutable,
                        ty,
                        initial,
                    });
                }
                self.eat(K::Semi);
            }
        }
        Ok(Nominal {
            kind,
            bases,
            associated,
            fields,
            methods,
        })
    }

    fn function(&mut self, modifiers: Modifiers, member: bool) -> Result<Item> {
        let initializer = member && self.eat(K::Init);
        let name = if initializer {
            self.previous_ident()
        } else {
            self.expect(K::Func)?;
            self.ident()?
        };
        let generics = self.generics()?;
        self.expect(K::LParen)?;
        let mut params = Vec::new();
        let mut variadic = false;
        while !self.at(K::RParen) {
            let name = self.ident()?;
            self.expect(K::Colon)?;
            params.push(Param {
                name,
                ty: self.ty()?,
            });
            variadic = self.eat(K::Ellipsis);
            if variadic || !self.eat(K::Comma) {
                break;
            }
        }
        self.expect(K::RParen)?;
        let result = if !initializer && self.eat(K::Arrow) {
            Some(self.ty()?)
        } else {
            None
        };
        let super_args = if initializer && self.eat(K::Colon) {
            self.expect(K::Super)?;
            Some(self.arguments(false)?)
        } else {
            None
        };
        let body = self.at(K::LBrace).then(|| self.block()).transpose()?;
        let kind = ItemKind::Function(Function {
            initializer,
            variadic,
            params,
            result,
            super_args,
            body,
        });
        Ok(Item {
            name,
            generics,
            modifiers,
            kind,
        })
    }

    fn block(&mut self) -> Result<Block> {
        self.expect(K::LBrace)?;
        self.block_contents()
    }

    fn block_contents(&mut self) -> Result<Block> {
        self.nested(|p| {
            let mark = p.pending_stmts.len();
            while !p.eat(K::RBrace) {
                let stmt = p.statement()?;
                p.pending_stmts.push(stmt);
            }
            Ok(p.tree.statements.list(p.pending_stmts.drain(mark..)))
        })
    }

    fn statement(&mut self) -> Result<Stmt> {
        let start = self.current().span;
        let kind = match self.current().kind {
            K::Let | K::Var => {
                let mutable = self.at(K::Var);
                self.pos += 1;
                let name = self.ident()?;
                let ty = if self.eat(K::Colon) {
                    let ty = self.ty()?;
                    Some(self.tree.types.alloc(ty))
                } else {
                    None
                };
                self.expect(K::Assign)?;
                let value = self.expr()?;
                StmtKind::Local {
                    name,
                    mutable,
                    ty,
                    value,
                }
            }
            K::Return => {
                self.pos += 1;
                let no_value = matches!(
                    self.current().kind,
                    K::RBrace | K::Semi | K::Case | K::Default
                ) || self.source
                    [start.end as usize..self.current().span.start as usize]
                    .contains('\n');
                StmtKind::Return(if no_value { None } else { Some(self.expr()?) })
            }
            K::If => {
                self.pos += 1;
                let pattern = if self.eat(K::Case) {
                    let pattern = self.pattern(false)?;
                    self.expect(K::Assign)?;
                    Some(pattern)
                } else {
                    None
                };
                let binding = if pattern.is_none() && self.eat(K::Let) {
                    Some(self.binding_name()?)
                } else {
                    None
                };
                let condition = if let Some(name) = binding
                    && (self.is_receiver(name) || !self.eat(K::Assign))
                {
                    self.binding_read(name)
                } else {
                    self.condition()?
                };
                let yes = self.block()?;
                let no = if !self.eat(K::Else) {
                    Block::default()
                } else if self.at(K::If) {
                    let stmt = self.nested(Self::statement)?;
                    self.tree.statements.list([stmt])
                } else {
                    self.block()?
                };
                if let Some(pattern) = pattern {
                    let fallback = self.tree.patterns.alloc(Pattern {
                        span: start,
                        kind: PatternKind::Any,
                    });
                    StmtKind::IfCase(
                        condition,
                        vec![
                            Arm {
                                span: start,
                                pattern,
                                guard: None,
                                body: yes,
                            },
                            Arm {
                                span: start,
                                pattern: fallback,
                                guard: None,
                                body: no,
                            },
                        ],
                    )
                } else {
                    StmtKind::If {
                        binding,
                        condition,
                        yes,
                        no,
                    }
                }
            }
            K::While => {
                self.pos += 1;
                StmtKind::While(self.condition()?, self.block()?)
            }
            K::For => {
                self.pos += 1;
                let name = self.ident()?;
                self.expect(K::In)?;
                StmtKind::For(name, self.condition()?, self.block()?)
            }
            K::Switch => {
                let (expr, arms) = self.switch(|p| {
                    let mark = p.pending_stmts.len();
                    while !matches!(p.current().kind, K::Case | K::Default | K::RBrace) {
                        let stmt = p.statement()?;
                        p.pending_stmts.push(stmt);
                    }
                    Ok(p.tree.statements.list(p.pending_stmts.drain(mark..)))
                })?;
                StmtKind::Switch(expr, arms)
            }
            K::Break => {
                self.pos += 1;
                StmtKind::Break
            }
            K::Continue => {
                self.pos += 1;
                StmtKind::Continue
            }
            _ => {
                let target = self.expr()?;
                let op = match self.current().kind {
                    K::Assign => Some(None),
                    K::PlusEq => Some(Some(Binary::Add)),
                    K::MinusEq => Some(Some(Binary::Sub)),
                    K::StarEq => Some(Some(Binary::Mul)),
                    K::SlashEq => Some(Some(Binary::Div)),
                    K::PercentEq => Some(Some(Binary::Rem)),
                    _ => None,
                };
                if let Some(op) = op {
                    self.pos += 1;
                    StmtKind::Assign {
                        target,
                        op,
                        value: self.expr()?,
                    }
                } else {
                    StmtKind::Expr(target)
                }
            }
        };
        self.eat(K::Semi);
        Ok(Stmt {
            span: start.through(self.end()),
            kind,
        })
    }

    fn switch<B>(&mut self, body: fn(&mut Self) -> Result<B>) -> Result<(ExprId, Vec<Arm<B>>)> {
        self.expect(K::Switch)?;
        let subject = self.condition()?;
        self.expect(K::LBrace)?;
        let mut arms = Vec::new();
        while !self.eat(K::RBrace) {
            let span = self.current().span;
            let pattern = self.arm_pattern()?;
            let guard = if self.eat(K::Where) {
                Some(self.expr()?)
            } else {
                None
            };
            self.expect(K::Colon)?;
            let body = self.nested(body)?;
            self.eat(K::Semi);
            arms.push(Arm {
                span,
                pattern,
                guard,
                body,
            });
        }
        Ok((subject, arms))
    }

    fn arm_pattern(&mut self) -> Result<crate::Id<Pattern>> {
        let span = self.current().span;
        if self.eat(K::Default) {
            return Ok(self.tree.patterns.alloc(Pattern {
                span,
                kind: PatternKind::Any,
            }));
        }
        self.expect(K::Case)?;
        self.pattern(false)
    }

    fn pattern(&mut self, binding: bool) -> Result<crate::Id<Pattern>> {
        let span = self.current().span;
        let kind = if self.eat(K::Dot) {
            let name = self.ident()?;
            let fields = if self.eat(K::LParen) {
                if self.at(K::RParen) {
                    return Err(span.error("omit empty pattern parentheses"));
                }
                Some(self.nested(|p| p.list(K::RParen, |p| Ok((p.label()?, p.pattern(true)?))))?)
            } else {
                None
            };
            PatternKind::Case(name, fields)
        } else if self.eat(K::Null) {
            PatternKind::Null
        } else if self.eat(K::True) || self.eat(K::False) {
            PatternKind::Bool(self.tokens[self.pos - 1].kind == K::True)
        } else if self.eat(K::String) {
            let token = self.tokens[self.pos - 1];
            PatternKind::Text(
                self.tree
                    .strings
                    .alloc(std::mem::take(&mut self.literals[token.literal as usize])),
            )
        } else if self.at(K::Integer) || self.at(K::Minus) {
            let negative = self.eat(K::Minus);
            self.expect(K::Integer)?;
            let digits = self.text(self.tokens[self.pos - 1]);
            let number = digits
                .parse::<i128>()
                .map_err(|_| span.error("integer pattern out of range"))?;
            PatternKind::Int(if negative { -number } else { number })
        } else if self.at(K::Ident) {
            let name = self.ident()?;
            if &self.symbols[name.symbol] == "_" {
                PatternKind::Any
            } else if binding {
                PatternKind::Bind(name)
            } else {
                return Err(span.error("enum case patterns must start with '.'"));
            }
        } else {
            return Err(span.error("expected a pattern"));
        };
        Ok(self.tree.patterns.alloc(Pattern {
            span: span.through(self.end()),
            kind,
        }))
    }

    fn is_receiver(&self, name: Ident) -> bool {
        &self.symbols[name.symbol] == K::This.spelling()
    }

    fn binding_read(&mut self, name: Ident) -> ExprId {
        let kind = if self.is_receiver(name) {
            ExprKind::This
        } else {
            ExprKind::Name(name.symbol)
        };
        self.tree.exprs.alloc(Expr {
            span: name.span,
            kind,
        })
    }

    fn starts_parameter_list(&self) -> bool {
        let mut depth = 0;
        for (i, token) in self.tokens.iter().enumerate().skip(self.pos) {
            match token.kind {
                K::LParen => depth += 1,
                K::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        return self.tokens[i + 1].kind == K::In;
                    }
                }
                K::LBrace | K::RBrace => break,
                _ => {}
            }
        }
        false
    }

    fn closure(&mut self) -> Result<Expr> {
        let start = self.current().span;
        let is_async = self.eat(K::Async);
        self.expect(K::LBrace)?;
        let explicit = self.eat(K::LBracket);
        let captures = if explicit {
            self.list(K::RBracket, |p| {
                let weak = p.eat(K::Weak);
                let name = p.binding_name()?;
                let receiver = p.is_receiver(name);
                let value = if !receiver && p.eat(K::Assign) {
                    p.expr()?
                } else {
                    p.binding_read(name)
                };
                Ok(Capture {
                    name,
                    receiver,
                    weak,
                    value,
                })
            })?
        } else {
            vec![]
        };
        let mut params = vec![];
        // A leading parenthesis can also start the first body expression.
        let grouped = self.at(K::LParen) && self.starts_parameter_list();
        if grouped {
            self.expect(K::LParen)?;
        }
        if self.at(K::Ident)
            && (grouped || matches!(self.tokens[self.pos + 1].kind, K::Comma | K::In | K::Colon))
        {
            loop {
                let name = self.ident()?;
                let ty = if self.eat(K::Colon) {
                    Some(self.ty()?)
                } else {
                    None
                };
                params.push((name, ty));
                if !self.eat(K::Comma) {
                    break;
                }
            }
        }
        if grouped {
            self.expect(K::RParen)?;
        }
        if explicit || grouped || !params.is_empty() {
            self.expect(K::In)?;
        }
        let body = self.block_contents()?;
        let id = self.tree.closures.alloc(Closure {
            is_async,
            captures,
            params,
            body,
        });
        Ok(Expr {
            span: start.through(self.end()),
            kind: ExprKind::Closure(id),
        })
    }

    fn arguments(&mut self, trailing: bool) -> Result<ListId<Argument>> {
        let mark = self.pending_args.len();
        if !trailing || self.at(K::LParen) {
            self.expect(K::LParen)?;
            while !self.at(K::RParen) {
                let label = self.label()?;
                let value = self.expr()?;
                self.pending_args.push(Argument { label, value });
                if !self.eat(K::Comma) {
                    break;
                }
            }
            self.expect(K::RParen)?;
        }
        if trailing && self.at(K::LBrace) {
            let closure = self.closure()?;
            let value = self.tree.exprs.alloc(closure);
            self.pending_args.push(Argument { label: None, value });
        }
        Ok(self.tree.arguments.list(self.pending_args.drain(mark..)))
    }

    // A control-flow body cannot be a trailing argument. Nested parenthesized
    // expressions and call arguments are unambiguous and can enable it again.
    fn condition(&mut self) -> Result<ExprId> {
        self.parse_expr(false)
    }

    fn expr(&mut self) -> Result<ExprId> {
        self.parse_expr(true)
    }

    fn parse_expr(&mut self, trailing: bool) -> Result<ExprId> {
        let previous = std::mem::replace(&mut self.trailing, trailing);
        let expr = self.expression(0)?;
        self.trailing = previous;
        Ok(self.tree.exprs.alloc(expr))
    }

    fn expression(&mut self, min_bp: u8) -> Result<Expr> {
        self.nested(|p| p.pratt(min_bp))
    }

    fn pratt(&mut self, min_bp: u8) -> Result<Expr> {
        let token = *self.current();
        let start = token.span;
        let kind = match token.kind {
            K::Ident => ExprKind::Name(
                self.symbols
                    .intern(&self.source[start.start as usize..start.end as usize]),
            ),
            K::Integer | K::Float => {
                let text = self.tree.strings.alloc(self.text(token).to_owned());
                if token.kind == K::Integer {
                    ExprKind::Integer(text)
                } else {
                    ExprKind::Float(text)
                }
            }
            K::True | K::False => ExprKind::Bool(token.kind == K::True),
            K::String => ExprKind::String(
                self.tree
                    .strings
                    .alloc(std::mem::take(&mut self.literals[token.literal as usize])),
            ),
            K::Null => ExprKind::Null,
            K::This => ExprKind::This,
            K::Super => ExprKind::Super,
            K::Dot => {
                self.pos += 1;
                let name = self.ident()?;
                return self.postfix(
                    Expr {
                        span: start.through(name.span),
                        kind: ExprKind::ImplicitCase(name),
                    },
                    min_bp,
                );
            }
            K::Switch => {
                let (value, arms) = self.switch(Self::expr)?;
                let expr = Expr {
                    span: start.through(self.end()),
                    kind: ExprKind::Switch(value, arms.into_boxed_slice()),
                };
                return self.postfix(expr, min_bp);
            }
            K::Await => {
                self.pos += 1;
                let call = self.expression(15)?;
                let expr = Expr {
                    span: start.through(call.span),
                    kind: ExprKind::Await(self.tree.exprs.alloc(call)),
                };
                return self.postfix(expr, min_bp);
            }
            K::Async | K::LBrace => {
                let closure = self.closure()?;
                return self.postfix(closure, min_bp);
            }
            K::LParen => {
                self.pos += 1;
                let previous = std::mem::replace(&mut self.trailing, true);
                let inner = self.expression(0)?;
                self.trailing = previous;
                self.expect(K::RParen)?;
                return self.postfix(inner, min_bp);
            }
            K::Bang | K::Minus => {
                self.pos += 1;
                let op = if token.kind == K::Bang {
                    Unary::Not
                } else {
                    Unary::Negate
                };
                let inner = self.expression(15)?;
                let expr = Expr {
                    span: start.through(inner.span),
                    kind: ExprKind::Unary(op, self.tree.exprs.alloc(inner)),
                };
                return self.postfix(expr, min_bp);
            }
            _ => return Err(start.error("expected an expression")),
        };
        self.pos += 1;
        self.postfix(Expr { span: start, kind }, min_bp)
    }

    fn postfix(&mut self, mut expr: Expr, min_bp: u8) -> Result<Expr> {
        // Bound left-associated chains as well as recursive parser depth.
        for _ in 0..128 {
            let start = expr.span;
            let kind = if self.eat(K::Dot) {
                ExprKind::Member(self.tree.exprs.alloc(expr), self.ident()?)
            } else if self.eat(K::LBracket) {
                let index = self.expr()?;
                self.expect(K::RBracket)?;
                ExprKind::Index(self.tree.exprs.alloc(expr), index)
            } else if let Some(types) = self.call_types(&expr) {
                let types = self.tree.types.list(types);
                if self.at(K::Dot)
                    && let ExprKind::Name(name) = expr.kind
                {
                    ExprKind::Specialized(name, types)
                } else {
                    ExprKind::Call {
                        callee: self.tree.exprs.alloc(expr),
                        types,
                        args: self.arguments(self.trailing)?,
                    }
                }
            } else if let Some((op, left, right)) = infix(self.current().kind) {
                if left < min_bp {
                    return Ok(expr);
                }
                self.pos += 1;
                let rhs = self.expression(right)?;
                ExprKind::Binary(op, self.tree.exprs.alloc(expr), self.tree.exprs.alloc(rhs))
            } else {
                return Ok(expr);
            };
            expr = Expr {
                span: start.through(self.end()),
                kind,
            };
        }
        Err(expr.span.error("expression chain limit exceeded"))
    }

    // Only commit to explicit type arguments if the entire call prefix matches.
    // Otherwise '<' belongs to a comparison.
    fn call_types(&mut self, expr: &Expr) -> Option<Vec<Type>> {
        if self.at(K::LParen) || (self.trailing && self.at(K::LBrace)) {
            return Some(Vec::new());
        }
        if !matches!(expr.kind, ExprKind::Name(_) | ExprKind::Member(..))
            || !self.at(K::Lt)
            || self.current().span.start != expr.span.end
        {
            return None;
        }
        let saved = self.pos;
        self.pos += 1;
        if let Ok(types) = self.nested(Self::type_args)
            && (self.at(K::LParen)
                || (self.trailing && self.at(K::LBrace))
                || (self.at(K::Dot) && matches!(expr.kind, ExprKind::Name(_))))
        {
            return Some(types);
        }
        self.pos = saved;
        None
    }
}

fn infix(kind: K) -> Option<(Binary, u8, u8)> {
    use Binary::*;
    Some(match kind {
        K::Coalesce => (Coalesce, 1, 1),
        K::Or => (Or, 2, 3),
        K::And => (And, 4, 5),
        K::Eq => (Eq, 6, 7),
        K::Ne => (Ne, 6, 7),
        K::Lt => (Lt, 8, 9),
        K::Le => (Le, 8, 9),
        K::Gt => (Gt, 8, 9),
        K::Ge => (Ge, 8, 9),
        K::Plus => (Add, 10, 11),
        K::Minus => (Sub, 10, 11),
        K::Star => (Mul, 12, 13),
        K::Slash => (Div, 12, 13),
        K::Percent => (Rem, 12, 13),
        _ => return None,
    })
}
