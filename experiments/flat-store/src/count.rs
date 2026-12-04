//! Structural counting over the token stream from [`crate::lexer`].
//!
//! This is a one-pass structural counter, not a parser. It answers "how many
//! items, functions, blocks, statements, expressions, locals, patterns and type
//! nodes does this file contain, and where is each one", with rules it states:
//!
//! - **Items** are counted on the keyword at a point where an item can start: a
//!   `fn`, `struct`, `enum`, `union`, `trait`, `impl`, `mod`, `const`, `static`,
//!   `type`, `use`, `extern crate` or `macro_rules!`. Modifiers (`pub`,
//!   `pub(...)`, `unsafe`, `async`, `default`, `auto`, `extern "C"`, and the
//!   `const` of `const fn`) keep the position open, so the item behind them is
//!   still one item.
//! - **Functions** are `fn` items. A function with a `{` body is a body; a
//!   declaration (`fn f();`) is not.
//! - **Blocks** are `{}` groups that are function bodies or block expressions.
//!   Item bodies (`struct`/`enum`/`union`/`trait`/`impl`/`mod`) are not blocks;
//!   a struct literal's braces and a `use` group's braces are not either, and
//!   only the expressions inside them count.
//! - **Statements** are `;`-terminated units inside a function body or block,
//!   plus one per `match` arm. A `;` that terminates a nested item is that
//!   item's terminator, not a statement, and a function's tail expression is a
//!   trailing expression rather than a statement, as it is in rustc's HIR.
//! - **Locals** are `let` bindings.
//! - **Expressions** come from a one-token operand/operator machine: a primary
//!   operand where an operand is due (literal, path, block, paren, array,
//!   closure, control-flow expression), plus each operator that combines them.
//! - **Patterns** are `let` bindings, `match` arms and function parameters.
//! - **Type nodes** are identifiers and type constructors in a type position,
//!   approximated as "after `:` or `->`, until `=`, `,`, `;`, `)`, `{` or `}`".
//!
//! What it does not see, and never claims to:
//!
//! - **Macro bodies**: the body of a `macro_rules!` and the argument tokens of
//!   any macro invocation are balanced and skipped. An invocation is one
//!   expression site; nothing inside it is counted. `#[derive]`, `println!`,
//!   `vec![]` and every other expansion is therefore invisible here.
//! - **`cfg`**: nothing is evaluated, so `cfg`-off code written in the file is
//!   counted.
//! - **Generics**: generic parameters are counted per item, but nothing is
//!   instantiated, so the type arena holds declared types only.
//! - **Type inference**: no expression is typed, so this layer cannot see the
//!   monomorphised type set rustc would build. It sees declarations.

use crate::lexer::{Kind, Lexer, Token};

/// Which item a keyword introduced.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemKind {
    Fn,
    Struct,
    Enum,
    Union,
    Trait,
    Impl,
    Mod,
    Const,
    Static,
    TypeAlias,
    Use,
    ExternCrate,
    ExternBlock,
    Macro,
}

impl ItemKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemKind::Fn => "fn",
            ItemKind::Struct => "struct",
            ItemKind::Enum => "enum",
            ItemKind::Union => "union",
            ItemKind::Trait => "trait",
            ItemKind::Impl => "impl",
            ItemKind::Mod => "mod",
            ItemKind::Const => "const",
            ItemKind::Static => "static",
            ItemKind::TypeAlias => "type",
            ItemKind::Use => "use",
            ItemKind::ExternCrate => "extern_crate",
            ItemKind::ExternBlock => "extern_block",
            ItemKind::Macro => "macro",
        }
    }
}

/// The kind of syntax node, for the store's HIR arena.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NodeKind {
    Item,
    Stmt,
    Expr,
    Pat,
    Ty,
    Path,
}

impl NodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeKind::Item => "item",
            NodeKind::Stmt => "stmt",
            NodeKind::Expr => "expr",
            NodeKind::Pat => "pat",
            NodeKind::Ty => "ty",
            NodeKind::Path => "path",
        }
    }
}

/// One counted item, with the extent of its header inside the file.
#[derive(Clone, Debug)]
pub struct Item {
    /// Dense index within the file, so a body can name its owner.
    pub id: usize,
    pub kind: ItemKind,
    pub name: String,
    /// The module path this item sits in, `/`-joined, from the file's own path
    /// and every enclosing `mod`.
    pub module: String,
    pub generics: u32,
    /// Trait and outlives predicates this item's bounds and `where` clause
    /// declare, plus one for an `impl`'s self-predicate.
    pub preds: u32,
    pub params: u32,
    pub has_body: bool,
    pub lo: u32,
    pub width: u32,
}

/// One function body, with the structural counts the body arenas are priced on.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// The [`Item::id`] of the `fn` that owns this body.
    pub item: usize,
    pub lo: u32,
    pub width: u32,
    pub stmts: u32,
    pub locals: u32,
    pub scopes: u32,
    pub exprs: u32,
}

/// Everything the counter produces for one file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub tokens: u64,
    pub items: u64,
    pub fns: u64,
    pub fn_decls: u64,
    pub blocks: u64,
    /// Function bodies, which is one per `fn` with a `{}` body.
    pub bodies: u64,
    pub stmts: u64,
    pub locals: u64,
    pub exprs: u64,
    pub pats: u64,
    pub tys: u64,
    pub paths: u64,
    pub adts: u64,
    /// Trait and outlives predicates: generic bounds, `where` clauses and the
    /// self-predicate of an `impl`.
    pub preds: u64,
    pub traits: u64,
    pub impls: u64,
    pub mods: u64,
    pub uses: u64,
    pub macros: u64,
    pub attrs: u64,
    /// Tokens hidden inside a macro body or a macro invocation's arguments.
    pub macro_tokens: u64,
    /// Tokens hidden inside an attribute.
    pub attr_tokens: u64,
    /// `fn` keywords hidden inside a macro body or an invocation's arguments.
    pub hidden_fns: u64,
    /// `let` keywords hidden inside a macro body or an invocation's arguments.
    pub hidden_lets: u64,
    pub max_depth: u32,
}

impl Counts {
    /// Tokens this layer could not read: macro bodies, invocation arguments and
    /// attributes. They are already inside [`Counts::tokens`].
    pub fn unseen_tokens(&self) -> u64 {
        self.macro_tokens + self.attr_tokens
    }

    /// The share of recorded tokens that are hidden, 0-100.
    pub fn unseen_token_share(&self) -> f64 {
        if self.tokens == 0 {
            return 0.0;
        }
        self.unseen_tokens() as f64 / self.tokens as f64 * 100.0
    }

    pub fn add(&mut self, other: Counts) {
        self.tokens += other.tokens;
        self.items += other.items;
        self.fns += other.fns;
        self.fn_decls += other.fn_decls;
        self.blocks += other.blocks;
        self.bodies += other.bodies;
        self.stmts += other.stmts;
        self.locals += other.locals;
        self.exprs += other.exprs;
        self.pats += other.pats;
        self.tys += other.tys;
        self.paths += other.paths;
        self.adts += other.adts;
        self.preds += other.preds;
        self.traits += other.traits;
        self.impls += other.impls;
        self.mods += other.mods;
        self.uses += other.uses;
        self.macros += other.macros;
        self.attrs += other.attrs;
        self.macro_tokens += other.macro_tokens;
        self.attr_tokens += other.attr_tokens;
        self.hidden_fns += other.hidden_fns;
        self.hidden_lets += other.hidden_lets;
        self.max_depth = self.max_depth.max(other.max_depth);
    }

    /// Every HIR node the counter would push: one per counted unit.
    pub fn nodes(&self) -> u64 {
        self.items + self.stmts + self.exprs + self.pats + self.tys + self.paths
    }
}

/// Where counted structure goes. The ingest fills the store; the tests count.
pub trait Sink {
    fn item(&mut self, item: &Item);
    fn body(&mut self, body: &Body);
    fn node(&mut self, kind: NodeKind, lo: u32, width: u32);
}

/// A sink that throws structure away, for the counter's own tests.
#[derive(Default)]
pub struct Discard;

impl Sink for Discard {
    fn item(&mut self, _item: &Item) {}
    fn body(&mut self, _body: &Body) {}
    fn node(&mut self, _kind: NodeKind, _lo: u32, _width: u32) {}
}

/// Counts one file's structure. `module` is the file's own item path, used to
/// name definitions.
pub fn count(text: &str, module: &str, sink: &mut dyn Sink) -> Counts {
    Counter::new(text, module, sink).run()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SkipKind {
    None,
    Macro,
    Attr,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameKind {
    Item(ItemKind),
    Fn,
    Block,
    /// A struct literal, a `use` group or a const-generic brace group: no scope
    /// and no statements, but the expressions inside it are real.
    Literal,
}

impl FrameKind {
    fn counts_statements(self) -> bool {
        matches!(self, FrameKind::Fn | FrameKind::Block)
    }
}

#[derive(Clone, Copy)]
struct Frame {
    kind: FrameKind,
    /// An item declaration opened at this statement position; its `;` is the
    /// item's terminator rather than a statement.
    item_stmt: bool,
    /// Nesting of `()` and `[]` inside this frame: a `;` at either is part of an
    /// array type, a macro-free argument list or a `for` header, not a statement.
    paren: i32,
    bracket: i32,
    /// The `mod` stack depth when this frame opened.
    mod_depth: usize,
}

#[derive(Clone, Copy)]
struct BodyAcc {
    item: usize,
    lo: u32,
    stmts: u32,
    locals: u32,
    scopes: u32,
    exprs: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Head,
    Rest,
}

struct Header {
    kind: ItemKind,
    id: usize,
    name: String,
    lo: u32,
    generics: u32,
    comma_count: u32,
    saw_generic: bool,
    generics_done: bool,
    preds: u32,
    bound_expected: bool,
    in_where: bool,
    params: u32,
    phase: Phase,
    angle: i32,
    paren: i32,
    bracket: i32,
    paren_commas: u32,
    paren_seen: bool,
    saw_name: bool,
    value_kind: bool,
}

struct Counter<'a, 's> {
    lexer: Lexer<'a>,
    module: String,
    mods: Vec<String>,
    sink: &'s mut dyn Sink,
    counts: Counts,
    frames: Vec<Frame>,
    bodies: Vec<BodyAcc>,
    next_item: usize,
    header: Option<Header>,
    /// A token the header machine saw but did not consume and must be fed back.
    replay: Option<Token>,
    /// Nesting depth of a skipped region (attribute or macro body).
    skip: usize,
    /// What the outermost skipped region is, so its tokens are attributed.
    skip_kind: SkipKind,
    expect_operand: bool,
    type_ctx: bool,
    path_seg: bool,
    item_start: bool,
    last_ident: bool,
    last_angle: bool,
    pending_fn: bool,
    pending_item_body: Option<ItemKind>,
    pending_cond: bool,
    pending_block: bool,
    pending_macro: bool,
    /// A `let` has opened a pattern inside `if`/`while`: a brace here is the
    /// pattern's group (`TypePath { .. }`), not the condition's block.
    cond_let: bool,
}

impl<'a, 's> Counter<'a, 's> {
    fn new(text: &'a str, module: &str, sink: &'s mut dyn Sink) -> Self {
        Self {
            lexer: Lexer::new(text),
            module: module.to_string(),
            mods: Vec::new(),
            sink,
            counts: Counts::default(),
            frames: Vec::new(),
            bodies: Vec::new(),
            next_item: 0,
            header: None,
            replay: None,
            skip: 0,
            skip_kind: SkipKind::None,
            expect_operand: true,
            type_ctx: false,
            path_seg: false,
            item_start: true,
            last_ident: false,
            last_angle: false,
            pending_fn: false,
            pending_item_body: None,
            pending_cond: false,
            pending_block: false,
            pending_macro: false,
            cond_let: false,
        }
    }

    fn run(mut self) -> Counts {
        loop {
            let token = match self.replay.take() {
                Some(token) => token,
                None => self.lexer.advance(),
            };
            if token.kind == Kind::Eof {
                break;
            }
            self.counts.tokens += 1;
            if self.skip > 0 {
                self.skipped_token(token);
            } else if self.header.is_some() {
                self.header_token(token);
            } else {
                self.token(token);
            }
        }
        while let Some(body) = self.bodies.pop() {
            self.emit_body(body, 0);
        }
        self.counts
    }

    fn text(&self, token: Token) -> &'a str {
        &self.lexer.text()[token.lo as usize..token.hi() as usize]
    }

    fn counts_statements(&self) -> bool {
        self.frames
            .last()
            .is_some_and(|frame| frame.kind.counts_statements())
    }

    /// An item's HIR node spans the whole item, from its first keyword to its
    /// closing brace or terminator — the same extent `Item::lo`/`Item::width`
    /// carry — and not the one token that happened to finish it.
    fn item_node(&mut self, lo: u32, width: u32) {
        self.sink.node(NodeKind::Item, lo, width);
    }

    fn node(&mut self, kind: NodeKind, token: Token) {
        self.sink.node(kind, token.lo, token.width);
    }

    fn expr(&mut self, token: Token) {
        self.counts.exprs += 1;
        if let Some(body) = self.bodies.last_mut() {
            body.exprs += 1;
        }
        self.node(NodeKind::Expr, token);
    }

    fn stmt(&mut self, token: Token) {
        self.counts.stmts += 1;
        if let Some(body) = self.bodies.last_mut() {
            body.stmts += 1;
        }
        self.node(NodeKind::Stmt, token);
    }

    fn pat(&mut self, token: Token) {
        self.counts.pats += 1;
        self.node(NodeKind::Pat, token);
    }

    fn ty(&mut self, token: Token) {
        self.counts.tys += 1;
        self.node(NodeKind::Ty, token);
    }

    fn path(&mut self, token: Token) {
        self.counts.paths += 1;
        self.node(NodeKind::Path, token);
    }

    fn scope(&mut self) {
        if let Some(body) = self.bodies.last_mut() {
            body.scopes += 1;
        }
    }

    fn emit_body(&mut self, body: BodyAcc, width: u32) {
        self.counts.bodies += 1;
        self.sink.body(&Body {
            item: body.item,
            lo: body.lo,
            width,
            stmts: body.stmts,
            locals: body.locals,
            scopes: body.scopes,
            exprs: body.exprs,
        });
    }

    fn current_module(&self) -> String {
        if self.mods.is_empty() {
            self.module.clone()
        } else {
            format!("{}/{}", self.module, self.mods.join("/"))
        }
    }

    // ---- items --------------------------------------------------------------

    fn bump(&mut self, kind: ItemKind, has_body: bool) {
        self.counts.items += 1;
        match kind {
            ItemKind::Fn => {
                self.counts.fns += 1;
                if !has_body {
                    self.counts.fn_decls += 1;
                }
            }
            ItemKind::Struct | ItemKind::Enum | ItemKind::Union => self.counts.adts += 1,
            ItemKind::Trait => self.counts.traits += 1,
            ItemKind::Impl => self.counts.impls += 1,
            ItemKind::Mod => self.counts.mods += 1,
            ItemKind::Use | ItemKind::ExternCrate => self.counts.uses += 1,
            ItemKind::Macro => self.counts.macros += 1,
            _ => {}
        }
    }

    fn pred(&mut self, _token: Token) {
        self.counts.preds += 1;
        if let Some(header) = self.header.as_mut() {
            header.preds += 1;
        }
    }

    fn start_header(&mut self, kind: ItemKind, token: Token) {
        let id = self.next_item;
        self.next_item += 1;
        self.header = Some(Header {
            kind,
            id,
            name: String::new(),
            lo: token.lo,
            generics: 0,
            comma_count: 0,
            saw_generic: false,
            generics_done: false,
            preds: 0,
            bound_expected: false,
            in_where: false,
            params: 0,
            phase: Phase::Head,
            angle: 0,
            paren: 0,
            bracket: 0,
            paren_commas: 0,
            paren_seen: false,
            saw_name: false,
            value_kind: matches!(
                kind,
                ItemKind::Const | ItemKind::Static | ItemKind::TypeAlias
            ),
        });
    }

    fn finish_at_semi(&mut self, token: Token) {
        let Some(header) = self.header.take() else {
            return;
        };
        let width = token.hi().saturating_sub(header.lo);
        self.bump(header.kind, false);
        self.item_node(header.lo, width);
        self.sink.item(&Item {
            id: header.id,
            kind: header.kind,
            name: header.name,
            module: self.current_module(),
            generics: header.generics,
            preds: header.preds,
            params: header.params,
            has_body: false,
            lo: header.lo,
            width,
        });
        self.expect_operand = true;
        self.item_start = true;
    }

    fn finish_at_brace(&mut self, token: Token) {
        let Some(header) = self.header.take() else {
            return;
        };
        let width = token.lo.saturating_sub(header.lo);
        self.bump(header.kind, true);
        self.item_node(header.lo, width);
        if header.kind == ItemKind::Fn {
            self.pending_fn = true;
        } else {
            self.pending_item_body = Some(header.kind);
        }
        self.sink.item(&Item {
            id: header.id,
            kind: header.kind,
            name: header.name.clone(),
            module: self.current_module(),
            generics: header.generics,
            preds: header.preds,
            params: header.params,
            has_body: true,
            lo: header.lo,
            width,
        });
        if header.kind == ItemKind::Mod && !header.name.is_empty() {
            self.mods.push(header.name);
        }
        self.expect_operand = true;
    }

    fn header_token(&mut self, token: Token) {
        let Some(mut header) = self.header.take() else {
            return;
        };
        let text = self.text(token).to_string();
        let mut replay = None;
        match token.kind {
            Kind::Open('{') if header.angle == 0 && header.paren == 0 && header.bracket == 0 => {
                self.header = Some(header);
                self.finish_at_brace(token);
                replay = Some(token);
            }
            Kind::Open('{') => {
                // A brace inside a header group (a const generic, a field
                // attribute) is not the item's body.
                self.header = Some(header);
            }
            Kind::Open('(') => {
                if header.kind == ItemKind::Fn && header.paren == 0 {
                    header.paren = 1;
                    header.paren_seen = false;
                    header.paren_commas = 0;
                    self.type_ctx = false;
                } else {
                    header.paren += 1;
                    self.type_ctx = true;
                }
                self.header = Some(header);
            }
            Kind::Close(')') => {
                if header.paren == 1 {
                    header.params = if header.paren_seen {
                        header.paren_commas + 1
                    } else {
                        0
                    };
                }
                header.paren = (header.paren - 1).max(0);
                header.phase = Phase::Rest;
                self.type_ctx = false;
                self.header = Some(header);
            }
            Kind::Open('[') => {
                header.bracket += 1;
                self.type_ctx = true;
                self.header = Some(header);
            }
            Kind::Close(']') => {
                header.bracket = (header.bracket - 1).max(0);
                self.type_ctx = false;
                self.header = Some(header);
            }
            Kind::Punct
                if text == ";" && header.paren == 0 && header.bracket == 0 && header.angle == 0 =>
            {
                self.header = Some(header);
                self.finish_at_semi(token);
            }
            Kind::Punct if text == ";" => {
                self.header = Some(header);
            }
            Kind::Punct if text == "=" && header.value_kind => {
                self.bump(header.kind, false);
                let width = token.lo.saturating_sub(header.lo);
                self.item_node(header.lo, width);
                self.sink.item(&Item {
                    id: header.id,
                    kind: header.kind,
                    name: header.name,
                    module: self.current_module(),
                    generics: header.generics,
                    preds: header.preds,
                    params: header.params,
                    has_body: false,
                    lo: header.lo,
                    width,
                });
                self.expect_operand = true;
                self.type_ctx = false;
                self.item_start = false;
            }
            Kind::Punct if text == "<" => {
                if !header.generics_done {
                    header.angle += 1;
                }
                self.header = Some(header);
            }
            Kind::Punct if text == ">" || text == ">>" => {
                if !header.generics_done {
                    let by = if text == ">>" { 2 } else { 1 };
                    header.angle = (header.angle - by).max(0);
                    if header.angle == 0 {
                        header.generics = header.comma_count + u32::from(header.saw_generic);
                        header.generics_done = header.saw_generic || header.comma_count > 0;
                        header.phase = Phase::Rest;
                    }
                }
                self.last_angle = true;
                self.header = Some(header);
            }
            Kind::Punct if text == "," => {
                header.bound_expected = false;
                if header.angle > 0 && !header.generics_done {
                    header.comma_count += 1;
                } else if header.paren > 0 {
                    header.paren_commas += 1;
                    header.paren_seen = true;
                }
                self.type_ctx = false;
                self.header = Some(header);
            }
            Kind::Punct if text == "->" => {
                self.type_ctx = true;
                self.header = Some(header);
            }
            Kind::Punct if text == ":" => {
                // A colon in a generic bound or a `where` clause opens one
                // predicate; a colon in a field or parameter type does not.
                let bound = header.angle > 0 || header.in_where;
                header.bound_expected = bound;
                self.type_ctx = true;
                self.header = Some(header);
            }
            Kind::Punct if text == "+" && (header.angle > 0 || header.in_where) => {
                header.bound_expected = true;
                self.type_ctx = true;
                self.header = Some(header);
            }
            Kind::Ident
                if text == "where"
                    && header.angle == 0
                    && header.paren == 0
                    && header.bracket == 0 =>
            {
                header.in_where = true;
                self.header = Some(header);
            }
            Kind::Ident => {
                if header.bound_expected {
                    header.bound_expected = false;
                    self.header = Some(header);
                    self.pred(token);
                    self.type_ctx = true;
                    return;
                }
                if header.angle > 0 && !header.generics_done {
                    header.saw_generic = true;
                } else if !header.saw_name && header.paren == 0 && !is_modifier(&text) {
                    header.saw_name = true;
                    header.name = text.clone();
                }
                if header.paren > 0 {
                    header.paren_seen = true;
                }
                if self.type_ctx {
                    self.ty(token);
                } else if header.paren > 0 {
                    self.pat(token);
                }
                self.header = Some(header);
            }
            Kind::Lifetime => {
                if header.bound_expected {
                    // `T: 'a` is an outlives predicate, not a trait bound.
                    header.bound_expected = false;
                    self.header = Some(header);
                    self.pred(token);
                    return;
                }
                if header.angle > 0 && !header.generics_done {
                    header.saw_generic = true;
                }
                self.header = Some(header);
            }
            _ => {
                self.header = Some(header);
            }
        }
        if let Some(token) = replay {
            self.replay = Some(token);
        }
    }

    // ---- skipped regions ----------------------------------------------------

    fn skipped_token(&mut self, token: Token) {
        match self.skip_kind {
            SkipKind::Macro => self.counts.macro_tokens += 1,
            SkipKind::Attr => self.counts.attr_tokens += 1,
            SkipKind::None => {}
        }
        if token.kind == Kind::Ident {
            // The grep-visible keywords this layer skipped, so a reader can
            // reconcile `grep -c 'fn '` against the counter's rows.
            match self.text(token) {
                "fn" => self.counts.hidden_fns += 1,
                "let" => self.counts.hidden_lets += 1,
                _ => {}
            }
        }
        match token.kind {
            Kind::Open(_) => self.skip += 1,
            Kind::Close(_) => {
                self.skip = self.skip.saturating_sub(1);
                if self.skip == 0 {
                    // A macro definition or invocation has ended: whatever comes
                    // next can start an item, which is what follows a definition.
                    self.item_start = true;
                    self.skip_kind = SkipKind::None;
                }
            }
            _ => {}
        }
    }

    /// Consume one balanced delimiter group straight from the lexer, so a
    /// modifier like `pub(crate)` costs nothing else.
    fn skip_group(&mut self) {
        // Already past the opening delimiter.
        let mut depth = 1usize;
        loop {
            let token = self.lexer.advance();
            match token.kind {
                Kind::Eof => return,
                Kind::Open(_) => depth += 1,
                Kind::Close(_) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return;
                    }
                }
                _ => {
                    if depth == 0 {
                        return;
                    }
                }
            }
        }
    }

    // ---- the main token machine ---------------------------------------------

    fn token(&mut self, token: Token) {
        let text = self.text(token);
        let item_pos = std::mem::take(&mut self.item_start);
        match token.kind {
            Kind::Open(open) => self.open(open, token),
            Kind::Close(close) => self.close(close, token),
            Kind::Ident => self.ident(text, token, item_pos),
            Kind::Number | Kind::Str | Kind::Char => {
                if !self.type_ctx {
                    self.expr(token);
                } else {
                    self.path_seg = false;
                }
                self.expect_operand = false;
                self.path_seg = false;
                self.last_ident = false;
            }
            Kind::Lifetime => {
                if self.type_ctx {
                    self.ty(token);
                }
                self.last_ident = false;
            }
            Kind::Punct => self.punct(text, token),
            Kind::Eof => {}
        }
    }

    fn open(&mut self, open: char, token: Token) {
        if self.pending_macro {
            self.pending_macro = false;
            // A macro body or an invocation's arguments are balanced and skipped
            // from here, whatever the delimiter: `println!()`, `vec![]`, `m!{}`.
            self.skip = 1;
            self.skip_kind = SkipKind::Macro;
            self.last_ident = false;
            self.last_angle = false;
            return;
        }

        if open != '{' {
            if let Some(frame) = self.frames.last_mut() {
                if open == '(' {
                    frame.paren += 1;
                } else {
                    frame.bracket += 1;
                }
            }
            if open == '[' && self.path_seg {
                self.expr(token);
            } else if self.type_ctx {
                self.ty(token);
            } else {
                self.expr(token);
            }
            self.expect_operand = true;
            self.path_seg = false;
            self.last_ident = false;
            self.item_start = false;
            return;
        }

        let (kind, counted_expr) = if let Some(item) = self.pending_item_body.take() {
            (FrameKind::Item(item), false)
        } else if self.pending_fn {
            self.pending_fn = false;
            (FrameKind::Fn, false)
        } else if self.pending_cond && self.cond_let && (self.last_ident || self.path_seg) {
            // `if let Type::Path(TypePath { .. }) = target {`: the pattern's
            // brace groups the pattern; the condition's block is the brace after
            // the `=`, which clears `cond_let`.
            (FrameKind::Literal, false)
        } else if self.pending_cond || self.pending_block {
            self.pending_cond = false;
            self.pending_block = false;
            self.cond_let = false;
            (FrameKind::Block, self.expect_operand)
        } else if self.last_ident || self.path_seg || (self.last_angle && !self.expect_operand) {
            (FrameKind::Literal, false)
        } else {
            (FrameKind::Block, self.expect_operand)
        };

        if counted_expr {
            self.expr(token);
        }
        if kind.counts_statements() {
            self.counts.blocks += 1;
        }
        if kind == FrameKind::Fn {
            self.bodies.push(BodyAcc {
                item: self.next_item.saturating_sub(1),
                lo: token.lo,
                stmts: 0,
                locals: 0,
                scopes: 0,
                exprs: 0,
            });
        }
        if kind.counts_statements() {
            self.scope();
        }
        let mod_depth = if matches!(kind, FrameKind::Item(ItemKind::Mod)) {
            self.mods.len().saturating_sub(1)
        } else {
            self.mods.len()
        };
        self.frames.push(Frame {
            kind,
            item_stmt: false,
            paren: 0,
            bracket: 0,
            mod_depth,
        });
        self.expect_operand = true;
        self.type_ctx = false;
        self.path_seg = false;
        self.last_ident = false;
        self.last_angle = false;
        self.item_start = true;
    }

    fn close(&mut self, close: char, token: Token) {
        if close != '}' {
            if let Some(frame) = self.frames.last_mut() {
                if close == ')' {
                    frame.paren = (frame.paren - 1).max(0);
                } else {
                    frame.bracket = (frame.bracket - 1).max(0);
                }
            }
            self.expect_operand = false;
            self.path_seg = false;
            self.last_ident = false;
            self.last_angle = false;
            return;
        }
        let Some(frame) = self.frames.pop() else {
            return;
        };
        if frame.kind == FrameKind::Fn {
            if let Some(body) = self.bodies.pop() {
                let width = token.hi().saturating_sub(body.lo);
                self.emit_body(body, width);
            }
        }
        if frame.mod_depth < self.mods.len() {
            self.mods.truncate(frame.mod_depth);
        }
        self.expect_operand = false;
        self.type_ctx = false;
        self.path_seg = false;
        self.last_ident = false;
        self.last_angle = false;
        self.item_start = true;
    }

    fn ident(&mut self, text: &str, token: Token, item_pos: bool) {
        let was_path_seg = std::mem::take(&mut self.path_seg);
        if was_path_seg {
            self.path(token);
            self.expect_operand = false;
            self.last_ident = true;
            self.last_angle = false;
            return;
        }

        if item_pos {
            if text == "use" {
                self.emit_simple(ItemKind::Use, "use", token);
                return;
            }
            if text == "extern" {
                let next = self.lexer.peek();
                if next.kind == Kind::Ident && self.text(next) == "crate" {
                    self.emit_simple(ItemKind::ExternCrate, "extern crate", token);
                    return;
                }
                if next.kind == Kind::Str {
                    let _ = self.lexer.advance();
                    self.item_start = true;
                    self.last_ident = false;
                    return;
                }
                self.item_start = true;
                self.last_ident = false;
                return;
            }
            if text == "pub" {
                if self.lexer.peek().kind == Kind::Open('(') {
                    let _ = self.lexer.advance();
                    self.skip_group();
                }
                self.item_start = true;
                self.last_ident = false;
                return;
            }
            if text == "const" {
                let next = self.lexer.peek();
                if next.kind == Kind::Ident && self.text(next) == "fn" {
                    self.item_start = true;
                    self.last_ident = false;
                    return;
                }
            }
            if let Some(kind) = item_keyword(text) {
                self.start_header(kind, token);
                self.last_ident = false;
                return;
            }
            if is_modifier(text) {
                self.item_start = true;
                self.last_ident = false;
                return;
            }
        }

        match text {
            "let" => {
                if self.pending_cond {
                    // `if let`/`while let`: the pattern that follows can carry a
                    // brace group, which is not the condition's block.
                    self.cond_let = true;
                }
                if self.counts_statements() {
                    self.counts.locals += 1;
                    self.counts.pats += 1;
                    if let Some(body) = self.bodies.last_mut() {
                        body.locals += 1;
                    }
                    self.node(NodeKind::Pat, token);
                }
                self.expect_operand = false;
                self.type_ctx = false;
                self.last_ident = false;
                self.last_angle = false;
                return;
            }
            "if" | "match" | "while" | "for" | "loop" => {
                if !self.type_ctx {
                    self.expr(token);
                }
                self.pending_cond = true;
                self.cond_let = false;
                self.expect_operand = true;
                self.last_ident = false;
                self.last_angle = false;
                return;
            }
            "else" => {
                self.pending_cond = true;
                self.cond_let = false;
                self.expect_operand = true;
                self.last_ident = false;
                self.last_angle = false;
                return;
            }
            "unsafe" | "move" | "async" | "try" | "const" => {
                self.pending_block = true;
                self.expect_operand = true;
                self.last_ident = false;
                self.last_angle = false;
                return;
            }
            "return" | "break" | "continue" | "yield" => {
                if !self.type_ctx {
                    self.expr(token);
                }
                self.expect_operand = true;
                self.last_ident = false;
                self.last_angle = false;
                return;
            }
            "true" | "false" => {
                if !self.type_ctx {
                    self.expr(token);
                }
                self.expect_operand = false;
                self.last_ident = false;
                self.last_angle = false;
                return;
            }
            "dyn" | "impl" => {
                if self.type_ctx {
                    self.ty(token);
                } else {
                    self.path(token);
                }
                self.expect_operand = false;
                self.last_ident = false;
                self.last_angle = false;
                return;
            }
            "macro_rules" | "macro" => {
                self.emit_simple(ItemKind::Macro, text, token);
                self.pending_macro = true;
                self.last_ident = true;
                return;
            }
            "_" => {
                // A pattern site, not an expression: the site itself was
                // counted (a `let`, a parameter, a match arm).
                self.expect_operand = false;
                self.last_ident = false;
                self.last_angle = false;
                return;
            }
            _ => {}
        }

        if self.type_ctx {
            self.ty(token);
        } else if self.expect_operand {
            self.expr(token);
            self.path(token);
        } else {
            self.path(token);
        }
        self.expect_operand = false;
        self.type_ctx = false;
        self.last_ident = true;
        self.last_angle = false;
    }

    fn emit_simple(&mut self, kind: ItemKind, name: &str, token: Token) {
        let id = self.next_item;
        self.next_item += 1;
        self.bump(kind, false);
        self.item_node(token.lo, token.width);
        self.sink.item(&Item {
            id,
            kind,
            name: name.to_string(),
            module: self.current_module(),
            generics: 0,
            preds: 0,
            params: 0,
            has_body: false,
            lo: token.lo,
            width: token.width,
        });
        self.item_start = false;
        self.expect_operand = false;
        self.last_ident = false;
        self.last_angle = false;
    }

    fn punct(&mut self, text: &str, token: Token) {
        let was_last_ident = self.last_ident;
        self.last_ident = false;
        match text {
            ";" => {
                let (counts, item_stmt) = match self.frames.last_mut() {
                    Some(frame) => (
                        frame.kind.counts_statements() && frame.paren == 0 && frame.bracket == 0,
                        std::mem::take(&mut frame.item_stmt),
                    ),
                    None => (false, false),
                };
                if counts && !item_stmt {
                    self.stmt(token);
                }
                self.expect_operand = true;
                self.type_ctx = false;
                self.path_seg = false;
                self.item_start = true;
                self.last_angle = false;
            }
            "=>" => {
                if self.counts_statements() {
                    self.pat(token);
                    self.stmt(token);
                }
                self.expect_operand = true;
                self.type_ctx = false;
                self.path_seg = false;
            }
            "::" | "." => {
                self.path_seg = true;
                self.expect_operand = false;
                self.type_ctx = false;
                self.last_angle = false;
            }
            ":" | "->" => {
                self.type_ctx = true;
                self.expect_operand = false;
                self.path_seg = false;
                self.last_angle = false;
            }
            "=" => {
                self.cond_let = false;
                self.expect_operand = true;
                self.type_ctx = false;
                self.path_seg = false;
                self.last_angle = false;
            }
            "," => {
                self.expect_operand = true;
                self.type_ctx = false;
                self.path_seg = false;
                self.last_angle = false;
            }
            "!" => {
                if was_last_ident {
                    self.pending_macro = true;
                } else {
                    self.expr(token);
                    self.expect_operand = true;
                }
                self.last_angle = false;
            }
            "#" => {
                self.counts.attrs += 1;
                self.item_start = true;
                let next = self.lexer.peek();
                if next.kind == Kind::Open('[') {
                    let _ = self.lexer.advance();
                    self.skip = 1;
                    self.skip_kind = SkipKind::Attr;
                } else if next.kind == Kind::Punct && self.text(next) == "!" {
                    let _ = self.lexer.advance();
                    if self.lexer.peek().kind == Kind::Open('[') {
                        let _ = self.lexer.advance();
                        self.skip = 1;
                        self.skip_kind = SkipKind::Attr;
                    }
                }
                self.last_angle = false;
            }
            "|" | "||" => {
                self.expr(token);
                self.expect_operand = true;
                self.last_angle = false;
            }
            "&" => {
                if self.type_ctx {
                    self.ty(token);
                    self.expect_operand = false;
                } else {
                    self.expr(token);
                    self.expect_operand = true;
                }
                self.last_angle = false;
            }
            ">" | ">>" => {
                if !self.type_ctx {
                    self.expr(token);
                    self.expect_operand = true;
                    self.last_angle = true;
                }
            }
            "<" if self.type_ctx => {}
            "+" | "-" | "*" | "/" | "%" | "==" | "!=" | "<" | "<=" | ">=" | "&&" | "^" | "<<"
            | "&=" | "|=" | "^=" | "+=" | "-=" | "*=" | "/=" | "%=" | ".." | "..=" | "..."
            | "<-" => {
                if !self.type_ctx {
                    self.expr(token);
                    self.expect_operand = true;
                    self.last_angle = false;
                }
            }
            _ => {
                self.last_angle = false;
            }
        }
    }
}

fn item_keyword(text: &str) -> Option<ItemKind> {
    Some(match text {
        "fn" => ItemKind::Fn,
        "struct" => ItemKind::Struct,
        "enum" => ItemKind::Enum,
        "union" => ItemKind::Union,
        "trait" => ItemKind::Trait,
        "impl" => ItemKind::Impl,
        "mod" => ItemKind::Mod,
        "const" => ItemKind::Const,
        "static" => ItemKind::Static,
        "type" => ItemKind::TypeAlias,
        _ => return None,
    })
}

fn is_modifier(text: &str) -> bool {
    matches!(text, "unsafe" | "async" | "default" | "auto")
}
