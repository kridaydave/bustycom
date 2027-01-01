//! A recursive-descent statement parser and a precedence-climbing expression
//! parser for one function body, building the exact [`BodyTree`] the rest of the
//! compiler reads — no `syn`, no `proc_macro2`, one pass over the token vector.
//!
//! The tree this produces is deliberately identical to the one
//! [`crate::SynFrontend`] produces for the same source, down to every `Span`. The
//! differential test in `tests/fast_body_diff.rs` is what holds the two to it: it
//! parses every function body in the conformance corpus both ways and asserts the
//! trees are structurally equal, node for node and span for span.
//!
//! The shape of a parse is the shape of the language: a block is a statement list
//! and a tail expression, a statement is a `let`/`use`/nested item or an
//! expression, and an expression descends from assignment (loosest) through the
//! binary operators by precedence climbing to a primary. Every construct this
//! compiler's `BodyTree` can hold is built here; one it cannot is named, exactly
//! as the `syn` front end names it, so a refusal downstream reads the same either
//! way.

use crate::BodyInner;
use super::lex::{self, Delim, Kind, Token};
use crate::{
    ArmTree, ArrayLen, AssignExpr, BinOp, BodyTree, CallExpr, CallValueExpr, CastExpr, ClosureExpr, ClosureParamTree, ExprKind,
    ExprTree, FieldExpr, ForExpr, IfExpr, LetPatStmt, LetStmt, LoopExpr, MacroExpr, MatchExpr, MethodCallExpr,
    ConstArgExpr, DynBound, PatTree, PathExpr, PlaceTree, QualifiedPathExpr, StmtForm, StmtTree, StructLitExpr, TySrc, UnOp, UseLeaf,
    WhileExpr, CfgSet,
};
use busty_span::{FileId, Span};
use busty_store::{FieldName, FloatTy, IntTy};

/// The deepest expression this build parses before refusing it — mirrors
/// `MAX_EXPR_DEPTH` in the `syn` front end so the two refuse at the same depth.
/// What a `let` beside a `||` in a condition is refused with. rustc's own
/// sentence is "`||` operators are not supported in let chain conditions"; the
/// program is illegal, not unimplemented, and the wording here says which operator
/// the reader wrote rather than naming a chain that is not there.
pub(crate) const LET_CHAIN_OR_REFUSAL: &str = "a `||` operator beside a `let` in a condition";

/// 2,048, and `MAX_EXPR_DEPTH` in the `syn` front end carries the measurement behind
/// it: the walk builds a 3,328-term chain and aborts at 3,584 on the driver's 64 MiB
/// stack, so this is the guard 1.6x under that ceiling and 1.44x above the deepest
/// rung the portable ladder generates.
const MAX_EXPR_DEPTH: usize = 2048;
/// The deepest block this build parses before refusing it (mirrors `MAX_BLOCK_DEPTH`).
const MAX_BLOCK_DEPTH: usize = 12;

/// Why a body could not be parsed into this compiler's tree. The message is a
/// reader-facing refusal, and `span` points into `file` at the byte it stopped on.
#[derive(Clone, Debug)]
pub struct Refusal {
    pub span: Span,
    pub message: String,
}

/// Parse the braced body of a function — the whole `{ … }` block — from `src`,
/// which begins at absolute file offset `base` in `file`. Every span in the result
/// is an absolute byte range in `file`.
pub fn parse_body(src: &str, file: FileId, base: u32) -> Result<BodyTree, Refusal> {
    parse_body_cfg(src, file, base, &CfgSet::host())
}

/// [`parse_body`] against the crate's own cfg set: a nested item an attribute
/// gates (`#[cfg(feature = …)] enum …`) is decided here exactly as the `syn`
/// front end decides it in [`crate::parse_body_in`], so the two trees cannot
/// disagree about whether the item exists.
pub fn parse_body_cfg(src: &str, file: FileId, base: u32, cfg: &CfgSet) -> Result<BodyTree, Refusal> {
    // Inner attributes at the start of a body are rustc's, and neither this parser
    // nor `syn`'s can hold one: the driver takes them off the text and decides them
    // before either front end runs, and the take is repeated here so the two front
    // ends cannot disagree about a body the driver did not see first (a directive
    // inside one — `#![cfg(..)]` — is the driver's to refuse).
    let stripped = crate::strip_block_inner_attrs(src, file, base);
    let src = stripped.0.as_str();
    // The one door a refused body leaves by, and so the one place a refusal is
    // counted (`BUSTY_BODY_REFUSALS`): a count per refusal *site* would need an
    // edit at every `return Err` in this file and would still miss the lexer's
    // and the nested item mapper's, which are most of them.
    super::refusals::note_attempt();
    let outcome = match lex::lex(src, file, base) {
        Ok(lexed) => {
            let mut parser = Parser {
                src: lexed.src,
                tokens: lexed.tokens,
                pos: 0,
                file,
                expr_depth: 0,
                block_depth: 0,
                no_struct: false,
                stmt_pos: false,
                base: lexed.base,
                cfg: cfg.clone(),
            };
            parser.block_body()
        }
        Err(e) => Err(Refusal { span: Span::new(file, e.lo, 1), message: e.message }),
    };
    if let Err(refusal) = &outcome {
        super::refusals::note_refusal(src, base, refusal);
    }
    outcome
}

/// What the `#[…]` run in front of a position decided: whether a `#[cfg]` in it
/// drops the position, whether a `#[cfg_attr]` among them wrote an attribute this
/// parser cannot read — which is why it hands the body back rather than reading past
/// it — and, when what it wrote is an attribute the `syn` front end refuses on a
/// binding or a macro statement, the sentence that refusal carries. The sentence is
/// built by [`crate::stmt_attr_refusal`], the same function the `syn` front end uses,
/// so the two trees hold the same node. See [`Parser::gated_attributes`].
#[derive(Default)]
struct AttrGate {
    gated_out: bool,
    foreign: bool,
    refused: Option<String>,
    /// The attribute `refused` names and its own span. A position with a rule of
    /// its own words the sentence for itself — a pattern field is not a statement
    /// — and a refusal about one attribute underlines that attribute rather than
    /// the node it stands on, which is also the range the `syn` front end hands
    /// over.
    refused_attr: Option<(crate::Attr, Span)>,
}

struct Parser<'a> {
    src: &'a str,
    tokens: Vec<Token>,
    pos: usize,
    file: FileId,
    expr_depth: usize,
    block_depth: usize,
    /// Set while parsing a construct whose `{` begins its body rather than a
    /// struct literal — an `if`/`while`/`for`/`match` head.
    no_struct: bool,
    /// Set while the expression being parsed stands where a statement does. A
    /// leading block-like expression there (`if`, `match`, `while`, `loop`,
    /// `for`, `unsafe { … }`, `const { … }`, a bare block) ends at its closing
    /// brace, as `syn`'s `parse_with_earlier_boundary_rule` and rustc's statement
    /// grammar say: `if a > 3 { } (a, v)` is an `if` statement and then a tail
    /// tuple, not a call whose callee is the `if`. A `.` or `?` trailer still
    /// continues it there (`unsafe { … }.wrapping_shr(…)` is one expression). The
    /// first `postfix` chain reads and clears the flag, so only the leading
    /// expression of the statement is restricted.
    stmt_pos: bool,
    /// The absolute file offset of `src[0]`; token offsets are absolute.
    base: u32,
    /// The crate's cfg set, for the nested items delegated to the `syn` item
    /// mapper (their own `#[cfg]`/`#[derive]` attributes are decided there).
    cfg: CfgSet,
}

/// A parsed condition, before it is lowered to the tree the checker reads. A
/// `let` and the `&&` chain it sits in are the shapes the tree models.
enum Cond {
    Let { pattern: PatTree, scrutinee: ExprTree, span: Span },
    Bin(BinOp, Box<Cond>, Box<Cond>),
    Plain(ExprTree),
}

impl Cond {
    fn has_let(&self) -> bool {
        match self {
            Cond::Let { .. } => true,
            // An `||` with a `let` under it is not a chain, but it still has to
            // reach `condition_tree` to be refused with rustc's sentence rather
            // than the plain `let` wording of `cond_leaf`.
            Cond::Bin(BinOp::And | BinOp::Or, l, r) => l.has_let() || r.has_let(),
            Cond::Bin(_, _, _) => false,
            Cond::Plain(_) => false,
        }
    }
}

impl<'a> Parser<'a> {
    // ---- token access -------------------------------------------------------

    #[inline]
    fn tok(&self, ahead: usize) -> Token {
        self.tokens.get(self.pos + ahead).copied().unwrap_or_else(|| *self.tokens.last().expect("Eof"))
    }

    #[inline]
    fn cur(&self) -> Token {
        self.tok(0)
    }

    #[inline]
    fn text_between(&self, lo: u32, hi: u32) -> &'a str {
        &self.src[(lo - self.base) as usize..(hi - self.base) as usize]
    }

    fn text(&self, tok: Token) -> &'a str {
        let lo = (tok.lo - self.base) as usize;
        let hi = (tok.hi - self.base) as usize;
        &self.src[lo..hi]
    }

    #[inline]
    fn cur_text(&self) -> &'a str {
        self.text(self.cur())
    }

    /// The source text covering absolute bytes `[lo, hi)`, indexed into the slice.
    fn slice_between(&self, lo: u32, hi: u32) -> &'a str {
        &self.src[(lo - self.base) as usize..(hi - self.base) as usize]
    }

    #[inline]
    fn at_punct(&self, p: &str) -> bool {
        let t = self.cur();
        t.kind == Kind::Punct && self.text(t) == p
    }

    #[inline]
    fn at_kw(&self, kw: &str) -> bool {
        let t = self.cur();
        t.kind == Kind::Ident && self.text(t) == kw
    }

    #[inline]
    fn at_open(&self, d: Delim) -> bool {
        matches!(self.cur().kind, Kind::Open(x) if x == d)
    }

    #[inline]
    fn at_close(&self, d: Delim) -> bool {
        matches!(self.cur().kind, Kind::Close(x) if x == d)
    }

    /// Whether the `..` at the cursor is a rest — `P(a, ..)`, `[.., x]` — and not
    /// the start of an open range. A rest stands alone, so the token after it
    /// ends the run with a comma or closes the group; `Some(..=b'7')` and
    /// `(..5, _)` are ranges whose bound the checker reads.
    fn at_rest(&self) -> bool {
        if !self.at_punct("..") {
            return false;
        }
        match self.tok(1).kind {
            Kind::Punct => self.text(self.tok(1)) == ",",
            Kind::Close(_) | Kind::Eof => true,
            _ => false,
        }
    }

    #[inline]
    fn at_eof(&self) -> bool {
        self.cur().kind == Kind::Eof
    }

    fn bump(&mut self) -> Token {
        let t = self.cur();
        if t.kind != Kind::Eof {
            self.pos += 1;
        }
        t
    }

    fn eat_punct(&mut self, p: &str) -> bool {
        if self.at_punct(p) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        if self.at_kw(kw) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect_punct(&mut self, p: &str) -> Result<Token, Refusal> {
        if self.at_punct(p) {
            Ok(self.bump())
        } else {
            Err(self.unexpected(&format!("`{p}`")))
        }
    }

    fn expect_open(&mut self, d: Delim) -> Result<Token, Refusal> {
        if self.at_open(d) {
            Ok(self.bump())
        } else {
            Err(self.unexpected(&format!("`{}`", d.opening() as char)))
        }
    }

    fn expect_close(&mut self, d: Delim) -> Result<Token, Refusal> {
        if self.at_close(d) {
            Ok(self.bump())
        } else {
            Err(self.unexpected(&format!("`{}`", d.closing() as char)))
        }
    }

    fn expect_ident(&mut self) -> Result<&'a str, Refusal> {
        if self.cur().kind == Kind::Ident {
            let tok = self.bump();
            Ok(self.text(tok))
        } else {
            Err(self.unexpected("an identifier"))
        }
    }

    fn unexpected(&self, want: &str) -> Refusal {
        let t = self.cur();
        let got = if t.kind == Kind::Eof { "the end of the body".to_owned() } else { format!("`{}`", self.text(t)) };
        Refusal { span: t.span(self.file), message: format!("expected {want}, found {got}") }
    }

    /// The span from token index `start` through the last token consumed (at
    /// `pos`). This is the same byte range `syn`'s `join(first, last)` covers.
    fn span_from(&self, start: usize) -> Span {
        let lo = self.tokens[start].lo;
        let hi = self.tokens[self.pos.saturating_sub(1)].hi;
        self.span_between(lo, hi)
    }

    fn span_between(&self, lo: u32, hi: u32) -> Span {
        let width = hi.saturating_sub(lo).min(u16::MAX as u32) as u16;
        Span::new(self.file, lo, width)
    }

    fn tok_span(&self, tok: Token) -> Span {
        tok.span(self.file)
    }

    /// Run `f` with struct-literal recognition disabled, restoring it after — how a
    /// condition or scrutinee tells `if x {` from `if P { … }`.
    fn without_struct<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.no_struct;
        self.no_struct = true;
        let out = f(self);
        self.no_struct = saved;
        out
    }

    // ---- blocks & statements ------------------------------------------------

    fn block_body(&mut self) -> Result<BodyTree, Refusal> {
        self.expect_open(Delim::Brace)?;
        let body = self.stmt_list()?;
        self.expect_close(Delim::Brace)?;
        Ok(body)
    }

    fn stmt_list(&mut self) -> Result<BodyTree, Refusal> {
        let mut stmts: Vec<StmtTree> = Vec::new();
        // The index of the statement that ended the block's statements when it was
        // written bare, so that a `#[cfg]`-dropped statement after it can make it the
        // tail: `{ #[cfg(all())] { true } #[cfg(any())] { false } }` is `true`, and
        // the kept block would otherwise stay a statement whose value is dropped.
        let mut bare_last: Option<usize> = None;
        loop {
            if self.at_close(Delim::Brace) || self.at_eof() {
                break;
            }
            // A statement's `#[…]` run is judged before anything else: `#[cfg]`
            // decides whether the statement is written at all, and an attribute the
            // build cannot read keeps the statement for the checker to refuse by
            // name. The span still starts at the `#`, which is where the `syn`
            // front end's statement span starts.
            let start = self.pos;
            let gate = self.gated_attributes()?;
            let gated_out = gate.gated_out;
            if self.starts_item_stmt() && !self.at_kw("let") {
                // A nested item's own attributes are the item mapper's to read, and
                // they are still in the slice it is handed: only a `#[cfg]` that
                // drops the statement is decided here.
                let stmt = self.item_stmt(start)?;
                if !gated_out {
                    stmts.push(stmt);
                    bare_last = None;
                }
                continue;
            }
            // A `cfg_attr` whose meta this parser cannot read is the one case it still
            // hands back: the `syn` front end names it, and a parser that guessed
            // would read a position neither tree could compare.
            if gate.foreign {
                return Err(Refusal { span: self.tok_span(self.tokens[start]), message: "a statement attribute".to_owned() });
            }
            if self.starts_item_stmt() {
                // A binding is the statement the `syn` front end refuses an
                // unjudged attribute on before it reads the pattern, so the
                // refusal is decided before `item_stmt` builds the binding.
                let binding = self.at_kw("let");
                let mut stmt = self.item_stmt(start)?;
                stmt.form = attribute_judged(gate.refused.as_deref(), stmt.form, binding);
                if !gated_out {
                    stmts.push(stmt);
                    bare_last = None;
                }
                continue;
            }
            // An expression statement, or the block's tail.
            self.stmt_pos = true;
            let expr = self.expr()?;
            let is_macro = matches!(expr.kind, ExprKind::Macro(_));
            // `m! { … }` is a statement on its own; `m!(…)` is not.
            let brace_macro = is_macro
                && self.pos > 0
                && matches!(self.tokens[self.pos - 1].kind, Kind::Close(Delim::Brace));
            if self.eat_punct(";") {
                let span = self.span_from(start);
                // A statement whose expression is a macro carries the statement's
                // span on the inner expression too (that is how `Stmt::Macro` reads).
                let expr = if is_macro { ExprTree { span, kind: expr.kind } } else { expr };
                if !gated_out {
                    stmts.push(StmtTree { span, form: attribute_judged(gate.refused.as_deref(), StmtForm::Expr(expr), false) });
                    bare_last = None;
                }
            } else if self.at_close(Delim::Brace) || self.at_eof() {
                // The last statement written is the block's tail unless its `#[cfg]`
                // dropped it: a dropped statement contributes nothing, so the block
                // ends here and the statement the source wrote *before* it is the
                // tail if it was written bare.
                if !gated_out {
                    return Ok(BodyTree::new(BodyInner { stmts, tail: Some(Box::new(expr)) }));
                }
                break;
            } else if ends_statement_bare(&expr.kind) || brace_macro {
                // Rust's block expressions and a brace-delimited macro are
                // statements without a `;`. Everything else needs one, and no
                // newline supplies it: `let x = 1` on one line and `println!(…)`
                // on the next is the source's own error, so the body is refused
                // here and the `syn` front end names the token.
                if !gated_out {
                    let span = expr.span;
                    stmts.push(StmtTree { span, form: attribute_judged(gate.refused.as_deref(), StmtForm::Expr(expr), false) });
                    bare_last = Some(stmts.len() - 1);
                }
            } else {
                return Err(Refusal { span: self.tok_span(self.cur()), message: "expected `;`".to_owned() });
            }
        }
        // A statement the source wrote bare is the block's tail when nothing survives
        // after it: rustc decides "statement or value" by the *surviving* position, so
        // a kept block followed only by a `#[cfg]`-dropped one is the body's value.
        let mut tail = None;
        if let Some(index) = bare_last {
            if index + 1 == stmts.len() {
                if let Some(StmtTree { form: StmtForm::Expr(expr), .. }) = stmts.pop() {
                    tail = Some(Box::new(expr));
                }
            }
        }
        Ok(BodyTree::new(BodyInner { stmts, tail }))
    }

    /// Whether the current token opens one of rustc's block-like expressions,
    /// which a statement ends at — the same set [`ends_statement_bare`] names by
    /// kind, read here from the opening token so that a parenthesized one
    /// (`(if c { 1 } else { 2 })(x)`) is not mistaken for it.
    fn at_block_like(&self) -> bool {
        let t = self.cur();
        match t.kind {
            Kind::Open(Delim::Brace) => true,
            Kind::Ident => match self.text(t) {
                "if" | "match" | "while" | "loop" | "for" | "unsafe" => true,
                "const" => matches!(self.tok(1).kind, Kind::Open(Delim::Brace)),
                _ => false,
            },
            _ => false,
        }
    }

    fn starts_item_stmt(&self) -> bool {
        if self.cur().kind != Kind::Ident {
            return false;
        }
        // `const { … }` is an expression, not a `const` item.
        if self.at_kw("const") {
            return !matches!(self.tok(1).kind, Kind::Open(Delim::Brace));
        }
        matches!(
            self.cur_text(),
            "let" | "use" | "static" | "fn" | "struct" | "enum" | "union" | "impl" | "trait" | "mod" | "type"
                | "extern" | "macro_rules"
        )
    }

    fn item_stmt(&mut self, start: usize) -> Result<StmtTree, Refusal> {
        if self.at_kw("let") {
            return self.let_stmt(start);
        }
        if self.at_kw("use") {
            return self.use_stmt(start);
        }
        if self.at_kw("const") {
            return self.const_stmt(start);
        }
        // Every other nested item is delegated whole to the `syn` item mapper
        // over its own bytes: this parser has no item grammar (signatures,
        // generics and derives are the file front end's), and the mapper over
        // the same bytes at the same offset builds the same tree span for
        // span — the differential test holds it. A delegation that cannot
        // build the item refuses the body, so the caller falls back to the
        // `syn` body parser rather than reading a refusal the `syn` tree
        // would not have written.
        #[cfg(feature = "syn-frontend")]
        {
            let lo = self.tokens[start].lo;
            self.skip_item();
            let hi = self.tokens[self.pos.saturating_sub(1).min(self.tokens.len() - 1)].hi;
            let text = self.slice_between(lo, hi);
            let at = Span::new(self.file, lo, (hi - lo).min(u16::MAX as u32) as u16);
            return match crate::parse_item_spanned(text, at, &self.cfg) {
                Ok(tree) => Ok(StmtTree { span: self.span_from(start), form: StmtForm::Item(Box::new(tree)) }),
                Err(why) => Err(Refusal { span: self.tok_span(self.tokens[start]), message: why }),
            };
        }
        #[cfg(not(feature = "syn-frontend"))]
        {
            self.skip_item();
            Ok(StmtTree { span: self.span_from(start), form: StmtForm::Unsupported("a nested item".to_owned()) })
        }
    }

    fn let_stmt(&mut self, start: usize) -> Result<StmtTree, Refusal> {
        self.bump(); // let
        let (pat, annotated) = self.let_pattern()?;
        let single = single_binding(&pat);
        if let Some(()) = self.eat_punct("=").then_some(()) {
            let init = self.expr()?;
            // `let … else { … }` (an `else` block applies only with an initializer).
            let otherwise = if self.at_kw("else") {
                self.bump();
                Some(self.expr()?)
            } else {
                None
            };
            // A `let` is always terminated: the binding's scope starts where the
            // statement ends, and no newline ends it.
            if !self.eat_punct(";") {
                return Err(Refusal { span: self.tok_span(self.cur()), message: "expected `;`".to_owned() });
            }
            let span = self.span_from(start);
            if single.is_some() && otherwise.is_none() && !pat_is_pattern(&pat) {
                let (name, name_span, mutable) = single.unwrap();
                return Ok(StmtTree {
                    span,
                    form: StmtForm::Let(Box::new(LetStmt { is_const: false, name, name_span, mutable, ty: annotated, init: Some(init) })),
                });
            }
            // A pattern keeps the type written after it: the annotation is the
            // pattern's type as much as the initialiser's, and whether the two
            // agree is the checker's question.
            Ok(StmtTree { span, form: StmtForm::LetPat(Box::new(LetPatStmt { pattern: pat, ty: annotated, init, otherwise })) })
        } else {
            if !self.eat_punct(";") {
                return Err(Refusal { span: self.tok_span(self.cur()), message: "expected `;`".to_owned() });
            }
            let span = self.span_from(start);
            match single {
                Some((name, name_span, mutable)) if !pat_is_pattern(&pat) => Ok(StmtTree {
                    span,
                    form: StmtForm::Let(Box::new(LetStmt { is_const: false, name, name_span, mutable, ty: annotated, init: None })),
                }),
                _ => Ok(StmtTree { span, form: StmtForm::Unsupported("a binding pattern".to_owned()) }),
            }
        }
    }

    /// A `let` pattern, with a `: ty` annotation taken aside (syn wraps that in
    /// `Pat::Type`; this splits it the same way).
    fn let_pattern(&mut self) -> Result<(PatTree, Option<TySrc>), Refusal> {
        let pat = self.pattern()?;
        if self.eat_punct(":") {
            let ty = self.ty()?;
            Ok((pat, Some(ty)))
        } else {
            Ok((pat, None))
        }
    }

    fn const_stmt(&mut self, start: usize) -> Result<StmtTree, Refusal> {
        self.bump(); // const
        let name_tok = self.cur();
        let name = self.expect_ident()?.to_owned();
        let name_span = self.tok_span(name_tok);
        let ty = if self.eat_punct(":") { Some(self.ty()?) } else { None };
        self.expect_punct("=")?;
        let init = self.expr()?;
        self.eat_punct(";");
        let span = self.span_from(start);
        Ok(StmtTree {
            span,
            form: StmtForm::Let(Box::new(LetStmt { is_const: true, name, name_span, mutable: false, ty, init: Some(init) })),
        })
    }

    fn use_stmt(&mut self, start: usize) -> Result<StmtTree, Refusal> {
        self.bump(); // use
        let mut prefix: Vec<String> = Vec::new();
        let leading_colon = self.eat_punct("::");
        let mut out: Vec<UseLeaf> = Vec::new();
        self.flatten_use(leading_colon, &mut prefix, &mut out)?;
        self.eat_punct(";");
        Ok(StmtTree { span: self.span_from(start), form: StmtForm::Use(out) })
    }

    fn flatten_use(&mut self, leading_colon: bool, prefix: &mut Vec<String>, out: &mut Vec<UseLeaf>) -> Result<(), Refusal> {
        if self.at_punct("*") {
            let star = self.bump();
            out.push(UseLeaf { segments: prefix.clone(), leading_colon, alias: None, glob: true, span: self.tok_span(star) });
            return Ok(());
        }
        if self.at_open(Delim::Brace) {
            self.expect_open(Delim::Brace)?;
            while !self.at_close(Delim::Brace) {
                self.flatten_use(leading_colon, prefix, out)?;
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_close(Delim::Brace)?;
            return Ok(());
        }
        let name_tok = self.cur();
        let name = self.expect_ident()?.to_owned();
        prefix.push(name);
        if self.eat_punct("::") {
            self.flatten_use(leading_colon, prefix, out)?;
            prefix.pop();
            return Ok(());
        }
        if self.at_kw("as") {
            self.bump();
            let alias_tok = self.cur();
            let alias = if self.cur().kind == Kind::Ident && self.cur_text() == "_" {
                self.bump();
                "_".to_owned()
            } else {
                self.expect_ident()?.to_owned()
            };
            out.push(UseLeaf { segments: prefix.clone(), leading_colon, alias: Some(alias), glob: false, span: self.tok_span(alias_tok) });
            prefix.pop();
            return Ok(());
        }
        out.push(UseLeaf { segments: prefix.clone(), leading_colon, alias: None, glob: false, span: self.tok_span(name_tok) });
        prefix.pop();
        Ok(())
    }

    /// Skip one balanced group starting at the current open token, consuming its
    /// match. Used where a refusal must still make progress: returning without
    /// consuming leaves the caller looping on the same token forever.
    fn skip_balanced(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.cur().kind {
                Kind::Eof => return,
                Kind::Open(_) => {
                    depth += 1;
                    self.bump();
                }
                Kind::Close(_) => {
                    depth = depth.saturating_sub(1);
                    self.bump();
                    if depth == 0 {
                        return;
                    }
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    /// Skip a full nested item up to its closing `}` or `;`, tracking each
    /// delimiter by kind: an attribute's `]` or a signature's `)` closes a
    /// group the item opened, never the item itself, so counting every
    /// bracket alike stopped the skip (and the delegated slice) at the first
    /// `#[derive(…)]`'s close.
    fn skip_item(&mut self) {
        let mut stack: Vec<Delim> = Vec::new();
        loop {
            match self.cur().kind {
                Kind::Eof => return,
                Kind::Open(d) => {
                    stack.push(d);
                    self.bump();
                }
                Kind::Close(_) => {
                    let was = stack.pop();
                    self.bump();
                    if was == Some(Delim::Brace) && stack.is_empty() {
                        // A trailing `;` after the closing brace, or the item ends.
                        self.eat_punct(";");
                        return;
                    }
                    if stack.is_empty() && was.is_none() {
                        return;
                    }
                }
                Kind::Punct if stack.is_empty() && self.cur_text() == ";" => {
                    self.bump();
                    return;
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    // ---- expressions --------------------------------------------------------

    fn expr(&mut self) -> Result<ExprTree, Refusal> {
        self.expr_depth += 1;
        if self.expr_depth > MAX_EXPR_DEPTH {
            let span = self.tok_span(self.cur());
            self.expr_depth -= 1;
            // Consume the refused expression: syn's walk builds the whole tree
            // before refusing a level, and returning unconsumed here would spin
            // the enclosing statement loop on the same token.
            if matches!(self.cur().kind, Kind::Open(_)) {
                self.skip_balanced();
            } else {
                self.bump();
            }
            return Ok(ExprTree {
                span,
                kind: ExprKind::Unsupported(format!("an expression nested more than {MAX_EXPR_DEPTH} levels deep")),
            });
        }
        let built = self.assign();
        self.expr_depth -= 1;
        built
    }

    /// Assignment is the loosest form; its operands are ranges.
    fn assign(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        let lhs = self.range()?;
        let Some(op) = self.assign_op() else { return Ok(lhs) };
        self.bump(); // the operator
        let rhs = self.assign()?;
        let span = self.span_from(start);
        Ok(self.build_assign(lhs, op, rhs, span))
    }

    fn assign_op(&self) -> Option<AssignOp> {
        if self.cur().kind != Kind::Punct {
            return None;
        }
        Some(match self.cur_text() {
            "=" => AssignOp::Assign,
            "+=" => AssignOp::Compound(BinOp::Add),
            "-=" => AssignOp::Compound(BinOp::Sub),
            "*=" => AssignOp::Compound(BinOp::Mul),
            "/=" => AssignOp::Compound(BinOp::Div),
            "%=" => AssignOp::Compound(BinOp::Rem),
            "^=" => AssignOp::Compound(BinOp::BitXor),
            "&=" => AssignOp::Compound(BinOp::BitAnd),
            "|=" => AssignOp::Compound(BinOp::BitOr),
            "<<=" => AssignOp::Compound(BinOp::Shl),
            ">>=" => AssignOp::Compound(BinOp::Shr),
            _ => return None,
        })
    }

    fn build_assign(&mut self, lhs: ExprTree, op: AssignOp, rhs: ExprTree, span: Span) -> ExprTree {
        match op {
            AssignOp::Assign => self.assign_shape(lhs, rhs, span),
            AssignOp::Compound(binop) => {
                if !expr_side_effect_free(&lhs) {
                    // As the `syn` path: an indexed place whose index is not a
                    // name is bound once and written through the binding.
                    if let ExprKind::Index { base, index } = &lhs.kind {
                        if expr_side_effect_free(base) && !expr_side_effect_free(index) {
                            return crate::indexed_compound_assign(
                                (**base).clone(),
                                (**index).clone(),
                                binop,
                                rhs,
                                span,
                            );
                        }
                    }
                    return ExprTree {
                        span,
                        kind: ExprKind::Unsupported(format!(
                            "a compound assignment to `{}` (reading that place twice would evaluate it twice)",
                            render_place(&lhs)
                        )),
                    };
                }
                let inner = ExprTree { span, kind: ExprKind::Binary(binop, Box::new(lhs.clone()), Box::new(rhs)) };
                let built = self.assign_shape(lhs, inner, span);
                // The operator survives the desugaring: `a += b` means
                // `a = a + b` for a built-in type, and `AddAssign::add_assign(&mut
                // a, b)` for one whose impl the crate wrote. Which of the two it is
                // is a question about `a`'s type, so the checker asks it.
                match built.kind {
                    ExprKind::Assign(payload) => {
                        let AssignExpr { place, value, compound: _ } = *payload;
                        ExprTree { span, kind: ExprKind::Assign(Box::new(AssignExpr { place, compound: Some(binop), value })) }
                    }
                    other => ExprTree { span, kind: other },
                }
            }
        }
    }

    /// `place = value`, `base[index] = value`, `*p = value` — the shape of an
    /// assignment by the shape of its left side.
    fn assign_shape(&mut self, lhs: ExprTree, value: ExprTree, span: Span) -> ExprTree {
        let kind = match &lhs.kind {
            ExprKind::Index { base, index } => {
                ExprKind::IndexAssign { base: base.clone(), index: index.clone(), value: Box::new(value) }
            }
            ExprKind::Unary(UnOp::Deref, inner) => ExprKind::DerefAssign { place: inner.clone(), value: Box::new(value) },
            ExprKind::Path(payload) if payload.segments.as_slice() == ["_"] => ExprKind::Discard(Box::new(value)),
            _ => match place_of(&lhs) {
                Some(place) => ExprKind::Assign(Box::new(AssignExpr { place, compound: None, value: Box::new(value) })),
                // As the syn path names them: a field of an indexed value, and a
                // field of a temporary, are places this build does not project
                // into — refused by name rather than as an invalid left-hand side.
                None if field_base_is_index(&lhs) => {
                    ExprKind::Unsupported("an assignment to a field of an indexed value (`a[i].f = …`)".to_owned())
                }
                None => match &lhs.kind {
                    ExprKind::Field(field) => ExprKind::FieldAssign(Box::new(crate::FieldAssignExpr {
                        base: field.base.clone(),
                        field: field.field.clone(),
                        field_span: field.field_span,
                        value: Box::new(value),
                    })),
                    _ => ExprKind::NotAValue,
                },
                None => ExprKind::NotAValue,
            },
        };
        ExprTree { span, kind }
    }

    /// A range, which binds looser than every binary operator but tighter than
    /// assignment.
    fn range(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        if self.at_punct("..") || self.at_punct("..=") {
            let inclusive = self.at_punct("..=");
            self.bump();
            let end = if self.starts_expr() { Some(Box::new(self.binary(1)?)) } else { None };
            let span = self.span_from(start);
            return Ok(ExprTree { span, kind: ExprKind::Range { start: None, end, inclusive } });
        }
        let lhs = self.binary(1)?;
        if self.at_punct("..") || self.at_punct("..=") {
            let inclusive = self.at_punct("..=");
            self.bump();
            let end = if self.starts_expr() { Some(Box::new(self.binary(1)?)) } else { None };
            let span = self.span_from(start);
            return Ok(ExprTree { span, kind: ExprKind::Range { start: Some(Box::new(lhs)), end, inclusive } });
        }
        Ok(lhs)
    }

    /// Precedence climbing over the binary operators. `min` is the minimum
    /// left-binding power accepted; each operand is a `cast`, which sits between the
    /// binary operators and unary.
    fn binary(&mut self, min: u8) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        // Whether the leftmost primary was parenthesized: syn wraps it in an
        // `Expr::Paren`, which breaks a comparison chain and lets an operator
        // attach to a block-like; the unwrapped tree cannot tell, so the token
        // is remembered here for both decisions.
        let lhs_from_paren = matches!(self.tokens.get(self.pos).map(|t| t.kind), Some(Kind::Open(Delim::Paren)));
        let spine_start = self.expr_depth;
        // `stmt_pos` is this expression's own, read before `postfix` consumes it:
        // the boundary rule below is about a *statement* that opens with a
        // block-like, and it must not fire anywhere else. It is read, not taken —
        // `postfix` needs the same answer for its trailer rule.
        let at_statement = self.stmt_pos;
        let mut lhs = self.cast()?;;
        // A statement that opens with a block-like primary (`if`/`match`/loop/… or a
        // bare block) ends there: no infix operator may attach to it — the grammar
        // that makes `if … { … } -100` a statement followed by a tail, exactly as
        // the `syn` front end reads it. Only the leftmost primary counts, so a
        // parenthesized block-like still takes an operator, and `a + if …` is
        // unaffected (the `if` is that call's right operand).
        //
        // Anywhere but a statement the rule does not apply: a macro's argument list
        // is a plain expression list, so `println!("{}", unsafe { *p } + 1)` is one
        // expression and reading it as two refused a program rustc compiles.
        if at_statement && is_block_like(&lhs) {
            return Ok(lhs);
        }
        loop {
            let Some((op, prec)) = self.binop() else { break };
            if prec < min {
                break;
            }
            self.bump();
            // A chained comparison (`a < b < c`) is a syntax error in the grammar
            // syn reads — but only unparenthesized: syn keeps an `Expr::Paren`
            // node, so `(a < b) == true` is legal there and here. The fast tree
            // unwraps parens (as syn's lowering does), so the distinction has to
            // be made at the token level: the left operand is a chain exactly
            // when its first token is the token this loop started at and it was
            // not parenthesized. Track that with `lhs_from_paren` below.
            if matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge)
                && !lhs_from_paren
                && matches!(&lhs.kind, ExprKind::Binary(inner, _, _) if matches!(inner, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge))
            {
                return Err(Refusal { span: lhs.span, message: "comparison operators cannot be chained".to_owned() });
            }
            // Depth accounting as the syn walk counts it: syn recurses into the
            // left operand, so a left-associative chain (`1 + 1 + …`) nests one
            // level per operator and refuses at MAX_EXPR_DEPTH. The fast loop is
            // iterative, so the count is accumulated along the spine: it goes up
            // by one per operator folded here and comes back down only when the
            // enclosing `expr()` that started this binary parse returns.
            self.expr_depth += 1;
            if self.expr_depth > MAX_EXPR_DEPTH {
                self.expr_depth -= 1;
                return Ok(ExprTree {
                    span: lhs.span,
                    kind: ExprKind::Unsupported(format!("an expression nested more than {MAX_EXPR_DEPTH} levels deep")),
                });
            }
            let rhs = self.binary(prec + 1)?;
            let span = self.span_from(start);
            lhs = ExprTree { span, kind: ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)) };
            // An operator folded here stays folded into the spine this call
            // returns; the enclosing `expr()` frame owns the depth it entered
            // with, so hand it back only up to there.
            let _ = spine_start;
        }
        // Restore the depth this call entered with: operators folded above were
        // counted against this frame's budget, and the caller (`expr()`) will
        // account its own level. Without this, sibling expressions accumulate.
        // (The count is per-spine via the loop; nested `binary` calls for right
        // operands restore to what they entered with, which is one level in.)
        self.expr_depth = self.expr_depth.min(spine_start + 1).max(spine_start);
        Ok(lhs)
    }

    fn binop(&self) -> Option<(BinOp, u8)> {
        if self.cur().kind != Kind::Punct {
            return None;
        }
        Some(match self.cur_text() {
            "||" => (BinOp::Or, 1),
            "&&" => (BinOp::And, 2),
            // One level for every comparison, and none of them associates:
            // rustc's grammar is `<` `>` `<=` `>=` `==` `!=` at one precedence,
            // so `a == b < c` is a chain and a syntax error. Splitting `==`/`!=`
            // below the ordering operators let the tighter one be swallowed by
            // `binary(prec + 1)` on the right, where the chain check — which
            // reads the left operand — never saw it.
            "==" => (BinOp::Eq, 3),
            "!=" => (BinOp::Ne, 3),
            "<" => (BinOp::Lt, 3),
            ">" => (BinOp::Gt, 3),
            "<=" => (BinOp::Le, 3),
            ">=" => (BinOp::Ge, 3),
            "|" => (BinOp::BitOr, 4),
            "^" => (BinOp::BitXor, 5),
            "&" => (BinOp::BitAnd, 6),
            "<<" => (BinOp::Shl, 7),
            ">>" => (BinOp::Shr, 7),
            "+" => (BinOp::Add, 8),
            "-" => (BinOp::Sub, 8),
            "*" => (BinOp::Mul, 9),
            "/" => (BinOp::Div, 9),
            "%" => (BinOp::Rem, 9),
            _ => return None,
        })
    }

    /// `value as T`: binds tighter than the binary operators and looser than unary.
    fn cast(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        let mut e = self.unary()?;
        while self.at_kw("as") {
            self.bump();
            let ty = self.ty()?;
            let span = self.span_from(start);
            e = ExprTree { span, kind: ExprKind::Cast(Box::new(CastExpr { value: Box::new(e), ty })) };
        }
        Ok(e)
    }

    fn unary(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        if self.at_punct("-") {
            self.bump();
            let inner = self.unary()?;
            let span = self.span_from(start);
            return Ok(ExprTree { span, kind: ExprKind::Unary(UnOp::Neg, Box::new(inner)) });
        }
        if self.at_punct("!") {
            self.bump();
            let inner = self.unary()?;
            let span = self.span_from(start);
            return Ok(ExprTree { span, kind: ExprKind::Unary(UnOp::Not, Box::new(inner)) });
        }
        if self.at_punct("*") {
            self.bump();
            let inner = self.unary()?;
            let span = self.span_from(start);
            return Ok(ExprTree { span, kind: ExprKind::Unary(UnOp::Deref, Box::new(inner)) });
        }
        if self.at_punct("&") {
            let lo = self.tokens[start].lo;
            self.bump();
            return self.borrow(lo);
        }
        if self.at_punct("&&") {
            // `&&place` is two borrows, not the `&&` operator: in prefix position
            // rustc's parser splits the token, so `&&b` is `&(&b)` and `&&mut x`
            // is `&(&mut x)`. Reading the token as no expression at all refused
            // every program that wrote one — `println!("{}", &&b)` was "expected
            // an expression, found `&&`" — and the type arm below has split the
            // same token for the same reason.
            let amp = self.bump();
            let inner = self.borrow(amp.lo + 1)?;
            let span = self.span_between(amp.lo, inner.span.hi());
            return Ok(ExprTree { span, kind: ExprKind::Ref { mutable: false, inner: Box::new(inner) } });
        }
        self.postfix()
    }

    /// The borrow the `&` at byte `lo` opens, its token already consumed:
    /// `&place`, `&mut place`, or the raw `&raw const place`. `lo` is the `&`
    /// itself — one byte into a `&&`, for the second of the two borrows — and it
    /// is where the refusal for a `&raw` with neither mode points.
    fn borrow(&mut self, lo: u32) -> Result<ExprTree, Refusal> {
        // `&raw const place` / `&raw mut place`: rustc's raw borrow. It is a
        // distinct form from `&place` — the address without a reference in
        // between — so it is read as the tree `ptr::addr_of!` builds rather than
        // as a borrow of a place named `raw`.
        if self.at_kw("raw") {
            let after = self.tokens.get(self.pos + 1).filter(|next| next.kind == Kind::Ident).map(|next| self.text(*next).to_owned());
            if after.as_deref() == Some("const") || after.as_deref() == Some("mut") {
                self.bump();
                let mutable = self.eat_kw("mut");
                if !mutable && !self.eat_kw("const") {
                    let hi = self.tokens[self.pos.saturating_sub(1)].hi;
                    return Err(Refusal { span: self.span_between(lo, hi), message: "`&raw` without `const` or `mut`".to_owned() });
                }
                let inner = self.unary()?;
                let span = self.span_between(lo, inner.span.hi());
                return Ok(ExprTree { span, kind: ExprKind::AddrOfRaw { mutable, inner: Box::new(inner) } });
            }
        }
        let mutable = self.eat_kw("mut");
        let inner = self.unary()?;
        let span = self.span_between(lo, inner.span.hi());
        Ok(ExprTree { span, kind: ExprKind::Ref { mutable, inner: Box::new(inner) } })
    }

    fn postfix(&mut self) -> Result<ExprTree, Refusal> {
        // The span of a postfix chain starts at its leftmost token — a `(`, `[` or
        // primary — which is *not* the returned inner tree's span when the primary
        // was parenthesized (`(a).b` starts at the `(`). `start_lo` is that token's
        // byte, threaded into each suffix's span.
        let start_lo = self.tokens[self.pos].lo;
        // A leading block-like expression at statement position ends at its own
        // closing brace — only a `.` or `?` trailer continues it there, so
        // `unsafe { … }.wrapping_shr(…)` is one expression while
        // `if a > 3 { } (a, v)` is an `if` statement and a tail tuple. This is the
        // rule `syn` reads as `parse_with_earlier_boundary_rule`, and rustc's.
        let stmt_block_like = std::mem::take(&mut self.stmt_pos) && self.at_block_like();
        let mut e = self.primary()?;
        if stmt_block_like && !(self.at_punct(".") || self.at_punct("?")) {
            return Ok(e);
        }
        loop {
            if self.at_punct("?") {
                let q = self.bump();
                let span = self.span_between(start_lo, q.hi);
                e = ExprTree { span, kind: ExprKind::Try(Box::new(e)) };
            } else if self.at_punct(".") {
                e = self.field_or_method(e, start_lo)?;
            } else if self.at_open(Delim::Paren) {
                e = self.call_on(e, start_lo)?;
            } else if self.at_open(Delim::Bracket) {
                self.bump(); // [
                let index = self.expr()?;
                let close = self.expect_close(Delim::Bracket)?;
                let span = self.span_between(start_lo, close.hi);
                e = ExprTree { span, kind: ExprKind::Index { base: Box::new(e), index: Box::new(index) } };
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn field_or_method(&mut self, receiver: ExprTree, recv_lo: u32) -> Result<ExprTree, Refusal> {
        self.bump(); // .
        if self.at_kw("await") {
            let a = self.bump();
            let span = self.span_between(recv_lo, a.hi);
            return Ok(ExprTree { span, kind: ExprKind::Unsupported("an `.await`".to_owned()) });
        }
        if self.cur().kind == Kind::Int {
            let idx_tok = self.bump();
            let index: u32 = self.text(idx_tok).parse().unwrap_or(0);
            let span = self.span_between(recv_lo, idx_tok.hi);
            return Ok(ExprTree {
                span,
                kind: ExprKind::Field(Box::new(FieldExpr {
                    base: Box::new(receiver),
                    field: FieldName::Index(index),
                    field_span: self.tok_span(idx_tok),
                })),
            });
        }
        // `t.0.0` lexes as `t`, `.`, `0.0`: one float token covers every index in
        // the chain, and rustc's parser splits it part by part rather than
        // refusing a tuple index that is followed by another. `syn` reads
        // `(a).0.1` into one `Field` node per part, each spanning its own digits,
        // so this does the same — otherwise a body is refused here and the
        // argument list of a macro is a hard `BUSTY002` rather than a fallback.
        if self.cur().kind == Kind::Float {
            let float_tok = self.bump();
            let text = self.text(float_tok);
            let mut part_lo = float_tok.lo;
            let mut e = receiver;
            for part in text.split('.') {
                let part_hi = part_lo + part.len() as u32;
                let Ok(index) = part.replace('_', "").parse::<u32>() else {
                    return Err(Refusal { span: self.span_between(part_lo, part_hi), message: "expected unsuffixed integer".to_owned() });
                };
                let field_span = self.span_between(part_lo, part_hi);
                e = ExprTree {
                    span: self.span_between(recv_lo, part_hi),
                    kind: ExprKind::Field(Box::new(FieldExpr { base: Box::new(e), field: FieldName::Index(index), field_span })),
                };
                part_lo = part_hi + 1;
            }
            return Ok(e);
        }
        let name_tok = self.cur();
        let name = self.expect_ident()?.to_owned();
        let name_span = self.tok_span(name_tok);
        let mut type_args = Vec::new();
        if self.at_punct("::") && self.tok(1).kind == Kind::Punct && self.text(self.tok(1)) == "<" {
            self.bump(); // ::
            type_args = self.generic_args()?;
        }
        if self.at_open(Delim::Paren) {
            let args = self.call_args()?;
            let span = self.span_between(recv_lo, self.tokens[self.pos - 1].hi);
            return Ok(ExprTree {
                span,
                kind: ExprKind::MethodCall(Box::new(MethodCallExpr {
                    receiver: Box::new(receiver),
                    name,
                    name_span,
                    type_args,
                    args,
                })),
            });
        }
        let end_hi = if type_args.is_empty() { name_tok.hi } else { self.tokens[self.pos - 1].hi };
        let span = self.span_between(recv_lo, end_hi);
        if !type_args.is_empty() {
            return Ok(ExprTree { span, kind: ExprKind::Unsupported(format!("the method `{name}::<…>` with no call")) });
        }
        Ok(ExprTree {
            span,
            kind: ExprKind::Field(Box::new(FieldExpr { base: Box::new(receiver), field: FieldName::Named(name), field_span: name_span })),
        })
    }

    fn call_on(&mut self, callee: ExprTree, start_lo: u32) -> Result<ExprTree, Refusal> {
        let named = match &callee.kind {
            ExprKind::Path(p) => Some((p.segments.clone(), p.span)),
            _ => None,
        };
        let args = self.call_args()?;
        let span = self.span_between(start_lo, self.tokens[self.pos - 1].hi);
        // `(self.call)(…)`, `ops[i](…)`: the callee is a value rather than a name,
        // and the call happens at whatever signature that value has.
        let Some((segments, callee_span)) = named else {
            return Ok(ExprTree { span, kind: ExprKind::CallValue(Box::new(CallValueExpr { callee: Box::new(callee), args })) });
        };
        Ok(ExprTree {
            span,
            kind: ExprKind::Call(Box::new(CallExpr { callee: segments, callee_span, type_args: Vec::new(), args })),
        })
    }

    fn call_args(&mut self) -> Result<Vec<ExprTree>, Refusal> {
        self.expect_open(Delim::Paren)?;
        let mut args = Vec::new();
        while !self.at_close(Delim::Paren) {
            args.push(self.expr()?);
            if !self.eat_punct(",") {
                break;
            }
        }
        self.expect_close(Delim::Paren)?;
        Ok(args)
    }

    /// `< T, U >`: a turbofish's type-argument list; consumes the closing `>`.
    /// A `{ expr }` argument is a const expression, read whole for the folder
    /// registration runs — the same shapes `const_arg_src` carries on the syn
    /// side, so the two front ends build the same `TySrc`.
    fn generic_args(&mut self) -> Result<Vec<TySrc>, Refusal> {
        self.expect_punct("<")?;
        let mut args = Vec::new();
        while !self.at_close_angle() && !self.at_eof() {
            if self.cur().kind == Kind::Lifetime {
                self.bump();
            } else if self.at_open(Delim::Brace) || self.starts_const_arg() {
                args.push(self.const_arg()?);
            } else {
                args.push(self.ty()?);
            }
            if !self.eat_punct(",") {
                break;
            }
        }
        self.expect_close_angle()?;
        Ok(args)
    }

    /// One constant argument: `{ expr }` read whole for the folder, or a constant
    /// written without braces (`Cell::<Mark, 3>::filled(…)`). `syn` classifies a
    /// literal as `GenericArgument::Const` by its leading token and everything
    /// else as a type, so this is the same test, and the tree built here is the
    /// tree `const_arg_src` builds: a bare integer or `bool` literal is
    /// `TySrc::Const`, every other spelling goes through the folder.
    fn const_arg(&mut self) -> Result<TySrc, Refusal> {
        if self.at_open(Delim::Brace) {
            let block = self.block_expr()?;
            let tail = match &block.kind {
                ExprKind::Block(body) if body.stmts.is_empty() => body.tail.as_ref(),
                _ => None,
            };
            return match tail.and_then(|tail| const_arg_from_tree(tail)) {
                Some(folded) => Ok(TySrc::ConstExpr(Box::new(folded))),
                None => Err(Refusal { span: block.span, message: "a const argument this build cannot read".to_owned() }),
            };
        }
        let expr = self.unary()?;
        match &expr.kind {
            ExprKind::Int { value, .. } => match u64::try_from(value.get()) {
                Ok(value) => Ok(TySrc::Const(value)),
                Err(_) => Err(Refusal { span: expr.span, message: "a constant this build cannot hold".to_owned() }),
            },
            ExprKind::Bool(value) => Ok(TySrc::Const(u64::from(*value))),
            _ => match const_arg_from_tree(&expr) {
                Some(folded) => Ok(TySrc::ConstExpr(Box::new(folded))),
                None => Err(Refusal { span: expr.span, message: "a const argument this build cannot read".to_owned() }),
            },
        }
    }

    /// Whether the token at `pos` begins a const argument in `syn`'s grammar: an
    /// integer or `bool` literal, or `-`/`!` in front of one or in front of a
    /// name. A bare name is a type argument on both sides (which of a type and a
    /// const parameter it names is the scope's answer, not the parser's), a
    /// `{ … }` block is the arm above, and the literals `syn` does not fold into
    /// a constant (`'a'`, a string) are refused by `syn` too. `true`/`false` are
    /// keywords this lexer carries as identifiers, so they are named here or they
    /// reach `ty()` as a type called `true` — which is the wrong refusal for a
    /// spelling `syn` reads as a constant.
    fn starts_const_arg(&self) -> bool {
        fn foldable(p: &Parser<'_>, at: usize) -> bool {
            match p.tokens.get(at).map(|t| t.kind) {
                Some(Kind::Int) | Some(Kind::Ident) => true,
                _ => false,
            }
        }
        match self.cur().kind {
            Kind::Int => true,
            Kind::Ident => matches!(self.text(self.cur()), "true" | "false"),
            Kind::Punct => matches!(self.text(self.cur()), "-" | "!") && foldable(self, self.pos + 1),
            _ => false,
        }
    }

    fn at_close_angle(&self) -> bool {
        let t = self.cur();
        t.kind == Kind::Punct && self.text(t).starts_with('>')
    }

    /// Consume one `<`, splitting a `<<` — which the tokenizer writes as one
    /// token — so a qualified path that opens on one (`<<V as Vector>::Eq as
    /// CmpEq>::Mask`) is read exactly as `syn` reads it.
    fn expect_open_angle(&mut self) -> Result<(), Refusal> {
        let t = self.cur();
        if t.kind == Kind::Punct && self.text(t).starts_with('<') {
            if self.text(t).len() == 1 {
                self.bump();
            } else {
                self.tokens[self.pos] = Token { kind: Kind::Punct, lo: t.lo + 1, hi: t.hi };
            }
            Ok(())
        } else {
            Err(self.unexpected("`<`"))
        }
    }

    /// Consume one `>`, splitting a `>>`, `>=` or `>>=` into single `>`s exactly as
    /// `syn` reads type-argument closers.
    fn expect_close_angle(&mut self) -> Result<(), Refusal> {
        let t = self.cur();
        if t.kind == Kind::Punct && self.text(t).starts_with('>') {
            if self.text(t).len() == 1 {
                self.bump();
            } else {
                // Leave the trailing `>`-family bytes for the enclosing closer.
                self.tokens[self.pos] = Token { kind: Kind::Punct, lo: t.lo + 1, hi: t.hi };
            }
            Ok(())
        } else {
            Err(self.unexpected("`>`"))
        }
    }

    fn starts_expr(&self) -> bool {
        let t = self.cur();
        match t.kind {
            Kind::Close(_) | Kind::Eof => false,
            Kind::Punct => !matches!(self.text(t), ";" | "," | "=>" | "=" | ")" | "]"),
            _ => true,
        }
    }

    // ---- primaries ----------------------------------------------------------

    fn primary(&mut self) -> Result<ExprTree, Refusal> {
        let tok = self.cur();
        match tok.kind {
            Kind::Int => {
                self.bump();
                let (value, suffix) = parse_int(self.text(tok)).map_err(|m| Refusal { span: self.tok_span(tok), message: m })?;
                Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::Int { value, suffix } })
            }
            Kind::Float => {
                self.bump();
                let (value, suffix) = parse_float(self.text(tok)).map_err(|m| Refusal { span: self.tok_span(tok), message: m })?;
                Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::Float { value, suffix } })
            }
            Kind::Str => {
                self.bump();
                let value = match unescape_str(inner_of(self.text(tok), 1)) {
                    Ok(value) => value,
                    // A malformed escape is a program rustc refuses, and the
                    // sentence rustc refuses it with is the one this build can
                    // already say; falling back to `syn` would refuse the same
                    // program with "cannot parse string into token stream".
                    Err(message) => return Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::Unsupported(message) }),
                };
                Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::Str(value) })
            }
            Kind::RawStr => {
                self.bump();
                let value = raw_str_value(self.text(tok)).map_err(|m| Refusal { span: self.tok_span(tok), message: m })?;
                Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::Str(value) })
            }
            Kind::Byte => {
                self.bump();
                let byte = match parse_byte(self.text(tok)) {
                    Ok(byte) => byte,
                    Err(message) => return Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::Unsupported(message) }),
                };
                Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::Int { value: (byte as i128).into(), suffix: Some(IntTy::U8) } })
            }
            Kind::ByteStr => {
                self.bump();
                let bytes = match parse_byte_str(self.text(tok)) {
                    Ok(bytes) => bytes,
                    Err(message) => return Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::Unsupported(message) }),
                };
                Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::ByteStr(bytes) })
            }
            Kind::CStr => {
                self.bump();
                Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::Unsupported(format!("the literal `{}`", self.text(tok))) })
            }
            Kind::Char => {
                self.bump();
                let c = match parse_char(self.text(tok)) {
                    Ok(c) => c,
                    Err(message) => return Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::Unsupported(message) }),
                };
                Ok(ExprTree { span: self.tok_span(tok), kind: ExprKind::Char(c) })
            }
            // `'a: loop …`: a label names the loop it opens.
            Kind::Lifetime => self.labelled_loop(),
            Kind::Ident => self.ident_primary(),
            Kind::Open(Delim::Paren) => self.paren_or_tuple(),
            Kind::Open(Delim::Bracket) => self.array_or_repeat(),
            Kind::Open(Delim::Brace) => self.block_expr(),
            Kind::Punct if self.cur_text() == "::" => self.path_expr(),
            // `<T as Trait>::N`: an associated constant read through a trait —
            // and `<<T as A>::B as C>::D::N`, whose opening `<<` is one token.
            Kind::Punct if self.cur_text().starts_with('<') => self.qualified_path_expr(),
            // A closure with no `move` arrives as a primary starting at `|`/`||`.
            Kind::Punct if matches!(self.cur_text(), "|" | "||") => self.closure_expr(),
            _ => Err(self.unexpected("an expression")),
        }
    }

    fn ident_primary(&mut self) -> Result<ExprTree, Refusal> {
        match self.cur_text() {
            "true" => {
                let t = self.bump();
                return Ok(ExprTree { span: self.tok_span(t), kind: ExprKind::Bool(true) });
            }
            "false" => {
                let t = self.bump();
                return Ok(ExprTree { span: self.tok_span(t), kind: ExprKind::Bool(false) });
            }
            "if" => return self.if_expr(),
            "while" => return self.while_expr(self.pos, None),
            "loop" => return self.loop_expr(self.pos, None),
            "for" => return self.for_expr(self.pos, None),
            "match" => return self.match_expr(),
            "unsafe" => return self.unsafe_expr(),
            "return" => return self.return_expr(),
            "break" => return self.break_expr(),
            "continue" => return self.continue_expr(),
            "move" if self.tok(1).kind == Kind::Punct && matches!(self.text(self.tok(1)), "|" | "||") => {
                return self.closure_expr()
            }
            "const" if matches!(self.tok(1).kind, Kind::Open(Delim::Brace)) => {
                self.bump(); // const
                return self.block_expr();
            }
            _ => {}
        }
        if self.cur().kind == Kind::Punct && matches!(self.cur_text(), "|" | "||") {
            return self.closure_expr();
        }
        self.path_expr()
    }

    fn return_expr(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        self.bump(); // return
        let value = if self.starts_value() { Some(Box::new(self.expr()?)) } else { None };
        Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Return(value) })
    }

    fn break_expr(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        self.bump(); // break
        // `break 'a`: the label names the loop it leaves, and is resolved to one
        // by the check.
        if self.cur().kind == Kind::Lifetime {
            let label = self.bump();
            let name = self.text(label).trim_start_matches('\'').to_owned();
            if self.starts_value() {
                let vstart = self.pos;
                let _value = self.expr()?;
                let text = self.slice_between(self.tokens[vstart].lo, self.tokens[self.pos - 1].hi).to_owned();
                return Ok(ExprTree {
                    span: self.span_from(start),
                    kind: ExprKind::Unsupported(format!("a labelled `break` with a value (`break '{name} {text}`)")),
                });
            }
            return Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Break { label: Some(name) } });
        }
        if self.starts_value() {
            let vstart = self.pos;
            let _value = self.expr()?;
            let text = self.slice_between(self.tokens[vstart].lo, self.tokens[self.pos - 1].hi).to_owned();
            return Ok(ExprTree {
                span: self.span_from(start),
                kind: ExprKind::Unsupported(format!("a `break` with a value (`break {text}`)")),
            });
        }
        Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Break { label: None } })
    }

    fn continue_expr(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        self.bump(); // continue
        if self.cur().kind == Kind::Lifetime {
            let label = self.bump();
            let name = self.text(label).trim_start_matches('\'').to_owned();
            return Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Continue { label: Some(name) } });
        }
        Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Continue { label: None } })
    }

    /// Whether the current token can begin a value (a `return`/`break` operand).
    fn starts_value(&self) -> bool {
        let t = self.cur();
        match t.kind {
            Kind::Eof | Kind::Close(_) => false,
            Kind::Punct => !matches!(self.text(t), ";" | "}" | ")" | "]" | "," | "{"),
            _ => true,
        }
    }

    /// A path, or a path followed by a call, a turbofish, a struct literal or a
    /// macro invocation.
    /// `<T as Trait>::N`: an associated constant read through the trait that
    /// declares it — the qualified path the `syn` front end lowers to
    /// [`ExprKind::QualifiedPath`]. `<T>::N` is the same tree with no trait
    /// named, which is a primitive's own constant (`<u16>::BITS`) or an inherent
    /// impl's; `syn` reads both shapes, so a macro argument written either way is
    /// the tree an initialiser already gets.
    ///
    /// The path may walk associated types before it reads: `::Mask::first_offset`
    /// after a qualifier is two items, and `syn` carries the same tail.
    fn qualified_path_expr(&mut self) -> Result<ExprTree, Refusal> {
        // The `<` is read before the split, because a `<<` leaves the second byte
        // as the token's start and the path's own span begins at the first.
        let start_lo = self.cur().lo;
        self.expect_open_angle()?;
        let self_ty = self.ty()?;
        let trait_path = if self.eat_kw("as") {
            self.qualified_trait_path()?
        } else {
            Vec::new()
        };
        self.expect_close_angle()?;
        if !self.eat_punct("::") {
            return Err(self.unexpected("`::`"));
        }
        let mut items = vec![self.expect_ident()?.to_owned()];
        while self.at_punct("::") && self.tok(1).kind == Kind::Ident {
            self.bump(); // ::
            items.push(self.expect_ident()?.to_owned());
        }
        let span = self.span_between(start_lo, self.tokens[self.pos.saturating_sub(1)].hi);
        Ok(ExprTree {
            span,
            kind: ExprKind::QualifiedPath(Box::new(QualifiedPathExpr { self_ty, trait_path, items, span })),
        })
    }

    /// The trait a qualified path names: `TryFrom<i64>` is the name `TryFrom` with
    /// its arguments read and dropped, which is what the `syn` front end carries, so
    /// both trees spell one trait path. Without the argument list the token after
    /// the name is `<` where the expression expects `>`, and the whole body was
    /// refused — the one shape clap_builder's value parser is written in.
    fn qualified_trait_path(&mut self) -> Result<Vec<String>, Refusal> {
        let mut segments = Vec::new();
        if self.at_punct("::") {
            self.bump();
            segments.push("::".to_owned());
        }
        segments.push(self.expect_ident()?.to_owned());
        loop {
            if self.cur().kind == Kind::Punct && self.text(self.cur()).starts_with('<') {
                let _ = self.generic_args()?;
            }
            if !(self.at_punct("::") && self.tok(1).kind == Kind::Ident) {
                break;
            }
            self.bump();
            segments.push(self.expect_ident()?.to_owned());
        }
        Ok(segments)
    }

    fn path_expr(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        let (segments, _leading, path_span, last_args, leading_arg_lists) = self.path_with_args()?;
        // A macro invocation: `path ! (…)`.
        if self.at_punct("!") {
            self.bump();
            return self.macro_after_path(segments, _leading, start);
        }
        // A struct literal: `path { … }`, unless a struct here would be the head of
        // a block (`if x {`, `match x {`).
        // A turbofish on the template is the instantiation the literal builds
        // (`Wrap::<i64> { v: 0 }`); more than one list is the same shape a call
        // refuses, so it is read as the last one and the others ignored — there is
        // only ever one segment that can carry them on a struct literal's path.
        if self.at_open(Delim::Brace) && !self.no_struct {
            let mut type_args: Vec<TySrc> = Vec::new();
            for list in &leading_arg_lists {
                type_args.extend(list.iter().cloned());
            }
            type_args.extend(last_args.iter().cloned());
            return self.struct_literal(segments, type_args, start);
        }
        // A call: `path (…)`, with the turbofish as its type arguments.
        if self.at_open(Delim::Paren) {
            let mut type_args: Vec<TySrc> = Vec::new();
            let mut lists = 0;
            for list in &leading_arg_lists {
                lists += 1;
                type_args.extend(list.iter().cloned());
            }
            if !last_args.is_empty() {
                lists += 1;
                type_args.extend(last_args.iter().cloned());
            }
            if lists > 1 {
                // Consume the call we refuse: `postfix` would otherwise re-enter
                // on the same `(` forever.
                let _ = self.call_args();
                return Ok(ExprTree {
                    span: self.span_from(start),
                    kind: ExprKind::Unsupported("a call whose path writes type arguments on a type as well as on the function".to_owned()),
                });
            }
            let args = self.call_args()?;
            let span = self.span_from(start);
            return Ok(ExprTree {
                span,
                kind: ExprKind::Call(Box::new(CallExpr { callee: segments, callee_span: path_span, type_args, args })),
            });
        }
        let span = self.span_from(start);
        // `f::<T>` with no call names one instantiation; arguments on an
        // *earlier* segment (`Punctuated::<Self, Token![,]>::parse_terminated`)
        // instantiate the qualifier the associated item is read from.
        let mut qualifier_type_args: Vec<TySrc> = Vec::new();
        if leading_arg_lists.len() > 1 || (!leading_arg_lists.is_empty() && !last_args.is_empty()) {
            return Ok(ExprTree { span, kind: ExprKind::Unsupported(format!("the path `{}`", segments.join("::"))) });
        }
        if let Some(list) = leading_arg_lists.into_iter().next() {
            qualifier_type_args = list;
        }
        Ok(ExprTree {
            span,
            kind: ExprKind::Path(Box::new(PathExpr { segments, type_args: last_args, qualifier_type_args, span })),
        })
    }

    /// Read a dotted path, collecting per-segment turbofish arguments. Returns the
    /// segments (a leading `::` kept as a `"::"` segment), whether there was a
    /// leading `::`, the path's span, the last segment's arguments, and every
    /// earlier segment's argument list.
    fn path_with_args(&mut self) -> Result<(Vec<String>, bool, Span, Vec<TySrc>, Vec<Vec<TySrc>>), Refusal> {
        let start = self.pos;
        let mut segments: Vec<String> = Vec::new();
        let mut leading = false;
        if self.at_punct("::") {
            self.bump();
            leading = true;
            segments.push("::".to_owned());
        }
        let mut leading_arg_lists: Vec<Vec<TySrc>> = Vec::new();
        let last_args: Vec<TySrc>;
        loop {
            let name = self.expect_ident()?.to_owned();
            segments.push(name);
            // A turbofish on this segment.
            let mut args_here = Vec::new();
            if self.at_punct("::") && self.tok(1).kind == Kind::Punct && self.text(self.tok(1)) == "<" {
                self.bump(); // ::
                args_here = self.generic_args()?;
            }
            if self.at_punct("::") && self.tok(1).kind == Kind::Ident {
                // Another segment follows; this segment's args are leading.
                if !args_here.is_empty() {
                    leading_arg_lists.push(args_here);
                }
                self.bump(); // ::
                continue;
            }
            last_args = args_here;
            break;
        }
        let path_span = self.span_from(start);
        Ok((segments, leading, path_span, last_args, leading_arg_lists))
    }

    fn paren_or_tuple(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        self.bump(); // (
        if self.at_close(Delim::Paren) {
            self.bump();
            return Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Unit });
        }
        let first = self.expr()?;
        if self.eat_punct(",") {
            let mut elems = vec![first];
            loop {
                if self.at_close(Delim::Paren) {
                    break;
                }
                elems.push(self.expr()?);
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_close(Delim::Paren)?;
            return Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Tuple(elems) });
        }
        self.expect_close(Delim::Paren)?;
        // A parenthesized expression is the inner expression's own tree.
        Ok(first)
    }

    fn array_or_repeat(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        self.bump(); // [
        if self.at_close(Delim::Bracket) {
            self.bump();
            return Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Array { elements: Vec::new() } });
        }
        let first = self.expr()?;
        if self.eat_punct(";") {
            let len_start = self.pos;
            let len = self.expr()?;
            let len_span = self.span_from(len_start);
            self.expect_close(Delim::Bracket)?;
            return Ok(ExprTree {
                span: self.span_from(start),
                kind: ExprKind::Repeat { value: Box::new(first), len: Box::new(len), len_span },
            });
        }
        let mut elems = vec![first];
        while self.eat_punct(",") {
            if self.at_close(Delim::Bracket) {
                break;
            }
            elems.push(self.expr()?);
        }
        self.expect_close(Delim::Bracket)?;
        Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Array { elements: elems } })
    }

    fn block_expr(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        self.block_depth += 1;
        if self.block_depth > MAX_BLOCK_DEPTH {
            let span = self.tok_span(self.cur());
            self.block_depth -= 1;
            // Consume the block we refuse: the `syn` walk never descends here,
            // and returning unconsumed spins the enclosing statement loop.
            self.skip_balanced();
            return Ok(ExprTree {
                span: self.span_from(start),
                kind: ExprKind::Unsupported(format!("a block nested more than {MAX_BLOCK_DEPTH} levels deep")),
            });
        }
        let body = self.block_body()?;
        self.block_depth -= 1;
        Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Block(Box::new(body)) })
    }

    /// A block that is a loop/`if` body: its braces are not an `ExprKind::Block`.
    fn block_as_body(&mut self) -> Result<BodyTree, Refusal> {
        let start = self.pos;
        self.block_depth += 1;
        if self.block_depth > MAX_BLOCK_DEPTH {
            let span = self.tok_span(self.cur());
            self.block_depth -= 1;
            self.skip_balanced();
            let span = self.span_from(start);
            return Ok(BodyTree::new(BodyInner {
                stmts: vec![StmtTree {
                    span,
                    form: StmtForm::Unsupported(format!("a block nested more than {MAX_BLOCK_DEPTH} levels deep")),
                }],
                tail: None,
            }));
        }
        let body = self.block_body()?;
        self.block_depth -= 1;
        Ok(body)
    }

    fn unsafe_expr(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        self.bump(); // unsafe
        let block = self.block_expr()?;
        Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Unsafe(Box::new(block)) })
    }

    fn if_expr(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        self.bump(); // if
        let cond = self.without_struct(|p| p.cond())?;
        let then = self.block_as_body()?;
        let otherwise = if self.at_kw("else") {
            self.bump();
            Some(Box::new(if self.at_kw("if") { self.if_expr()? } else { self.block_expr()? }))
        } else {
            None
        };
        let span = self.span_from(start);
        if cond.has_let() {
            Ok(self.condition_tree(cond, then, otherwise, span))
        } else {
            let cond = self.cond_leaf(cond);
            Ok(ExprTree { span, kind: ExprKind::If(Box::new(IfExpr { cond: Box::new(cond), then, otherwise })) })
        }
    }

    /// `'a: loop …`, `'a: while …`, `'a: for … in …`: the label is read here and
    /// given to the loop head it opens. A label on anything else — rustc's
    /// labelled block — is refused by name.
    fn labelled_loop(&mut self) -> Result<ExprTree, Refusal> {
        // The loop's span starts at its label, which is the span `syn` gives a
        // labelled loop and the one a reader of a diagnostic expects.
        let start = self.pos;
        let label_tok = self.bump();
        let label = self.text(label_tok).trim_start_matches('\'').to_owned();
        if !self.eat_punct(":") {
            return Err(self.unexpected("`:` after a label"));
        }
        match self.cur_text() {
            "while" => self.while_expr(start, Some(label)),
            "loop" => self.loop_expr(start, Some(label)),
            "for" => self.for_expr(start, Some(label)),
            _ => Err(Refusal {
                span: self.tok_span(label_tok),
                message: format!("a label on anything but a loop (`'{label}: …`)"),
            }),
        }
    }

    fn while_expr(&mut self, start: usize, label: Option<String>) -> Result<ExprTree, Refusal> {
        self.bump(); // while
        let cond = self.without_struct(|p| p.cond())?;
        let body = self.block_as_body()?;
        let span = self.span_from(start);
        if cond.has_let() {
            let leave = Some(Box::new(ExprTree { span, kind: ExprKind::Break { label: None } }));
            let test = self.condition_tree(cond, body, leave, span);
            return Ok(ExprTree {
                span,
                kind: ExprKind::Loop(Box::new(LoopExpr {
                    label,
                    body: BodyTree::new(BodyInner { stmts: vec![StmtTree { span, form: StmtForm::Expr(test) }], tail: None }),
                })),
            });
        }
        let cond = self.cond_leaf(cond);
        Ok(ExprTree { span, kind: ExprKind::While(Box::new(WhileExpr { label, cond: Box::new(cond), body })) })
    }

    /// Parse an `if`/`while` condition, folding a `let` (and the `&&` chain it sits
    /// in) into the [`Cond`] shape the lowering reads.
    ///
    /// `&&` binds tighter than `||` and both fold to the left, which is the tree the
    /// `syn` front end lowers a condition to. Folding the right operand by calling
    /// back into `cond` instead made the parse right-associative and gave `&&` and
    /// `||` the same precedence: `if a && b || c` read as `a && (b || c)`, a wrong
    /// answer rather than a refusal, since the two differ exactly when `a` is false
    /// and `c` is true.
    fn cond(&mut self) -> Result<Cond, Refusal> {
        let mut lhs = self.cond_and()?;
        while self.at_punct("||") {
            self.bump();
            let rhs = self.cond_and()?;
            lhs = Cond::Bin(BinOp::Or, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    /// A run of `&&` operands, the tighter of the condition's two levels.
    fn cond_and(&mut self) -> Result<Cond, Refusal> {
        let mut lhs = self.cond_operand()?;
        while self.at_punct("&&") {
            self.bump();
            let rhs = self.cond_operand()?;
            lhs = Cond::Bin(BinOp::And, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    /// One operand of a condition: a `let` pattern or an expression that stops above
    /// `&&`/`||`.
    fn cond_operand(&mut self) -> Result<Cond, Refusal> {
        if !self.at_kw("let") {
            return Ok(Cond::Plain(self.binary(3)?));
        }
        let start = self.pos;
        self.bump(); // let
        let pattern = self.pattern()?;
        self.expect_punct("=")?;
        let scrutinee = self.binary(3)?;
        let span = self.span_from(start);
        Ok(Cond::Let { pattern, scrutinee, span })
    }

    /// Lower a `let`/`&&` condition to the `match` it means — mirrors the `syn`
    /// path's `condition_tree`.
    fn condition_tree(&mut self, cond: Cond, then: BodyTree, otherwise: Option<Box<ExprTree>>, span: Span) -> ExprTree {
        match cond {
            Cond::Let { pattern, scrutinee, .. } => {
                let taken = ExprTree { span, kind: ExprKind::Block(Box::new(then)) };
                let untaken = otherwise.unwrap_or_else(|| Box::new(ExprTree { span, kind: ExprKind::Unit }));
                ExprTree {
                    span,
                    kind: ExprKind::Match(Box::new(MatchExpr {
                        scrutinee: Box::new(scrutinee),
                        for_head: false,
                        arms: vec![
                            ArmTree { pattern, guard: None, body: taken, span },
                            ArmTree { pattern: PatTree::Wild, guard: None, body: *untaken, span },
                        ],
                    })),
                }
            }
            Cond::Bin(BinOp::And, l, r) => {
                let taken = self.condition_tree(*r, then, otherwise.clone(), span);
                let then2 = BodyTree::new(BodyInner { stmts: Vec::new(), tail: Some(Box::new(taken)) });
                self.condition_tree(*l, then2, otherwise, span)
            }
            // `t || let Some(x) = o`: rustc forbids `||` beside a `let` in a
            // condition, which is the sentence it reports. The plain `let` wording
            // below would name a let-chain the program does not have — nothing here
            // is a chain, the `||` is what rustc refuses.
            Cond::Bin(op @ BinOp::Or, l, r) if l.has_let() || r.has_let() => ExprTree {
                span,
                kind: ExprKind::Unsupported(LET_CHAIN_OR_REFUSAL.to_owned()),
            },
            Cond::Bin(op, l, r) => {
                let cond = self.cond_leaf(Cond::Bin(op, l, r));
                ExprTree { span, kind: ExprKind::If(Box::new(IfExpr { cond: Box::new(cond), then, otherwise })) }
            }
            Cond::Plain(e) => ExprTree { span, kind: ExprKind::If(Box::new(IfExpr { cond: Box::new(e), then, otherwise })) },
        }
    }

    fn cond_leaf(&mut self, c: Cond) -> ExprTree {
        match c {
            Cond::Plain(e) => e,
            Cond::Bin(op, l, r) => {
                let left = self.cond_leaf(*l);
                let right = self.cond_leaf(*r);
                let span = left.span.to(right.span);
                ExprTree { span, kind: ExprKind::Binary(op, Box::new(left), Box::new(right)) }
            }
            Cond::Let { span, .. } => ExprTree { span, kind: ExprKind::Unsupported("a `let` expression (a let-chain)".to_owned()) },
        }
    }

    fn loop_expr(&mut self, start: usize, label: Option<String>) -> Result<ExprTree, Refusal> {
        self.bump(); // loop
        let body = self.block_as_body()?;
        Ok(ExprTree { span: self.span_from(start), kind: ExprKind::Loop(Box::new(LoopExpr { label, body })) })
    }

    fn for_expr(&mut self, start: usize, label: Option<String>) -> Result<ExprTree, Refusal> {
        self.bump(); // for
        // The head is a pattern and the checker lowers it as one, so it is read
        // here the way a `match` arm's is: `&b`, `(i, &b)` and a bare name are the
        // same shape to this layer.
        let head = self.pattern()?;
        if !self.eat_kw("in") {
            return Err(self.unexpected("`in`"));
        }
        let iter = self.without_struct(|p| p.expr())?;
        let body = self.block_as_body()?;
        let span = self.span_from(start);
        Ok(ExprTree { span, kind: ExprKind::For(Box::new(ForExpr { label, head, iter: Box::new(iter), body })) })
    }

    /// The `#[…]` run in front of a position an attribute gates — a struct-literal
    /// field, a match arm, a statement — consumed and judged. `gated_out` is `true`
    /// when a `#[cfg]` among them, however many `cfg_attr`s it was written inside,
    /// decides the position is not written at all; the predicate is read from the
    /// source and judged by the same `walk_attr`/`CfgSet` the `syn` front end uses,
    /// so the two trees cannot disagree about one build; a predicate this build
    /// cannot read keeps the position, and the judgement refuses it by name
    /// downstream rather than dropping something quietly. `carried` holds whatever
    /// survives that is not itself a decision — a `#[cfg_attr]` expands to the
    /// attributes it wrote — and only a lint level among those is inert
    /// ([`crate::lint_level_attr`]). Any other one is judged where the `syn` front end
    /// judges it, on a binding or a macro statement: `refused` carries the sentence
    /// [`crate::stmt_attr_refusal`] builds, and the statement keeps that refusal
    /// instead of handing the body back — a body this parser can read must produce a
    /// tree, or the two front ends disagree about a case neither of them compiled.
    /// Only a `cfg_attr` whose meta this parser cannot read at all stays `foreign`.
    fn gated_attributes(&mut self) -> Result<AttrGate, Refusal> {
        let mut gate = AttrGate::default();
        while self.at_punct("#") {
            let hash = self.cur();
            self.bump();
            let open = self.expect_open(Delim::Bracket)?;
            let mut close = open;
            let mut depth = 1usize;
            while depth > 0 {
                let token = self.bump();
                match token.kind {
                    Kind::Open(_) => depth += 1,
                    Kind::Close(_) => {
                        depth -= 1;
                        close = token;
                    }
                    Kind::Eof => return Err(self.unexpected("`]`")),
                    _ => {}
                }
            }
            match syn::parse_str::<syn::Meta>(self.slice_between(open.hi, close.lo)) {
                Ok(meta) => {
                    let run = crate::attr_run([&meta], Some(&self.cfg));
                    gate.gated_out |= run.gated_out;
                    for attr in &run.carried {
                        if gate.refused.is_none() && !crate::lint_level_attr(&attr.path) {
                            gate.refused = Some(crate::stmt_attr_refusal(attr));
                            // The attribute's own range, `#` through `]`: the
                            // `syn` front end hands over the same one, so a
                            // refusal about an attribute is one node in both trees.
                            let span = self.span_between(self.tok_span(hash).lo, close.hi);
                            gate.refused_attr = Some((attr.clone(), span));
                        }
                    }
                }
                // Nothing this parser can read: the `syn` front end refuses it by
                // name, and this one must not read past it.
                Err(_) => gate.foreign = true,
            }
        }
        Ok(gate)
    }

    fn match_expr(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        self.bump(); // match
        let scrutinee = self.without_struct(|p| p.expr())?;
        self.expect_open(Delim::Brace)?;
        let mut arms = Vec::new();
        while !self.at_close(Delim::Brace) && !self.at_eof() {
            let arm_start = self.pos;
            // `#[cfg(span_locations)] Some((lo, _frame)) => …` beside the arm this
            // host keeps: the gated arm is not compiled at all, so the pattern it
            // names is never read.
            let gated_out = self.gated_attributes()?.gated_out;
            let pattern = self.pattern()?;
            let guard = if self.at_kw("if") {
                self.bump();
                Some(self.expr()?)
            } else {
                None
            };
            self.expect_punct("=>")?;
            let body = self.expr()?;
            self.eat_punct(",");
            let span = self.span_from(arm_start);
            if !gated_out {
                arms.push(ArmTree { pattern, guard, body, span });
            }
        }
        self.expect_close(Delim::Brace)?;
        let span = self.span_from(start);
        Ok(ExprTree { span, kind: ExprKind::Match(Box::new(MatchExpr { scrutinee: Box::new(scrutinee), arms, for_head: false })) })
    }

    fn closure_expr(&mut self) -> Result<ExprTree, Refusal> {
        let start = self.pos;
        let by_move = self.eat_kw("move");
        let mut params = Vec::new();
        if self.cur().kind == Kind::Punct && self.cur_text() == "||" {
            self.bump();
        } else {
            self.expect_punct("|")?;
            while !self.at_punct("|") && !self.at_eof() {
                // A parameter is a pattern, and one pattern's worth of parse is
                // taken here rather than `pattern()`: the `|` that closes the list
                // is the same token an or-pattern separator is, so the list would
                // swallow it. `|(a, b)|`, `|S { x }|`, `|&x|`, `|mut x|` and
                // `|ref x|` all arrive through `pattern_single`.
                let start = self.pos;
                let pattern = self.pattern_single()?;
                let ty = if self.eat_punct(":") { Some(self.ty()?) } else { None };
                params.push(ClosureParamTree { pattern, ty, span: self.span_from(start) });
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_punct("|")?;
        }
        let ret = if self.eat_punct("->") { Some(self.ty()?) } else { None };
        let body = self.expr()?;
        Ok(ExprTree {
            span: self.span_from(start),
            kind: ExprKind::Closure(Box::new(ClosureExpr { params, body: Box::new(body), by_move, ret })),
        })
    }

    fn struct_literal(&mut self, path: Vec<String>, type_args: Vec<TySrc>, start: usize) -> Result<ExprTree, Refusal> {
        self.expect_open(Delim::Brace)?;
        let mut fields: Vec<(FieldName, ExprTree, Span)> = Vec::new();
        while !self.at_close(Delim::Brace) {
            if self.at_punct("..") {
                // `S { a: 1, ..base }`: the base is the rest of the value, and it
                // comes last — rustc refuses a comma after it. No comma is eaten
                // here, so `..base,` fails to close the brace and the body is
                // re-read by the `syn` front end, which reports where rustc does.
                self.bump();
                let base = self.expr()?;
                self.expect_close(Delim::Brace)?;
                // The `syn` front end stores the whole literal's span as the path span.
                let span = self.span_from(start);
                return Ok(ExprTree {
                    span,
                    kind: ExprKind::StructLit(Box::new(StructLitExpr {
                        path,
                        path_span: span,
                        type_args,
                        fields,
                        rest: Some(Box::new(base)),
                    })),
                });
            }
            // `Cursor { rest, #[cfg(span_locations)] off: … }`: a field initializer an
            // attribute gates, which decides whether the field is written at all.
            let gated_out = self.gated_attributes()?.gated_out;
            let field_start = self.pos;
            let (field, name_span) = if self.cur().kind == Kind::Int {
                let t = self.bump();
                (FieldName::Index(self.text(t).parse().unwrap_or(0)), self.tok_span(t))
            } else {
                let t = self.cur();
                (FieldName::Named(self.expect_ident()?.to_owned()), self.tok_span(t))
            };
            if self.eat_punct(":") {
                let value = self.expr()?;
                if !gated_out {
                    fields.push((field, value, self.span_from(field_start)));
                }
            } else {
                let value = ExprTree {
                    span: name_span,
                    kind: ExprKind::Path(Box::new(PathExpr { segments: vec![field_name_text(&field)], type_args: Vec::new(), span: name_span, qualifier_type_args: Vec::new() })),
                };
                if !gated_out {
                    fields.push((field, value, self.span_from(field_start)));
                }
            }
            if !self.eat_punct(",") {
                break;
            }
        }
        self.expect_close(Delim::Brace)?;
        // The `syn` front end stores the whole literal's span as the path span.
        let span = self.span_from(start);
        Ok(ExprTree { span, kind: ExprKind::StructLit(Box::new(StructLitExpr { path, path_span: span, type_args, fields, rest: None })) })
    }

    fn macro_after_path(&mut self, path: Vec<String>, leading_colon: bool, start: usize) -> Result<ExprTree, Refusal> {
        let delim = match self.cur().kind {
            Kind::Open(d) => d,
            _ => return Err(self.unexpected("a macro delimiter")),
        };
        self.bump(); // the opening delimiter
        let inner_start = self.pos;
        let mut depth = 1usize;
        while !self.at_eof() {
            match self.cur().kind {
                Kind::Open(_) => {
                    depth += 1;
                    self.bump();
                }
                Kind::Close(_) => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    self.bump();
                }
                _ => {
                    self.bump();
                }
            }
        }
        let inner_end = self.pos;
        self.expect_close(delim)?;
        let span = self.span_from(start);
        let inner_src = if inner_start < inner_end {
            self.slice_between(self.tokens[inner_start].lo, self.tokens[inner_end - 1].hi)
        } else {
            ""
        };
        let inner_base = if inner_start < inner_end { self.tokens[inner_start].lo } else { span.lo };
        self.build_macro(path, leading_colon, inner_src, inner_base, span, matches!(delim, Delim::Brace))
    }

    fn build_macro(&mut self, path: Vec<String>, leading_colon: bool, inner_src: &str, inner_base: u32, span: Span, brace_delimited: bool) -> Result<ExprTree, Refusal> {
        use std::str::FromStr as _;
        let tokens = proc_macro2::TokenStream::from_str(inner_src).unwrap_or_default();
        // `cfg!(predicate)` is the `bool` it decides, in a body as in a constant's
        // initialiser: one fold, shared with the `syn` front end, so the two trees
        // for one invocation are the same tree.
        if let Some(answer) = crate::cfg_bang_answer(&path, leading_colon, inner_src, &self.cfg) {
            return Ok(ExprTree { span, kind: ExprKind::Bool(answer) });
        }
        match parse_expr_list(inner_src, self.file, inner_base) {
            Ok(exprs) => {
                let string_at = |index: usize| -> Option<String> {
                    match exprs.get(index) {
                        Some(ExprTree { kind: ExprKind::Str(s), .. }) => Some(s.clone()),
                        _ => None,
                    }
                };
                let (format, sink, rest) = crate::macro_arguments(&path, exprs.len(), string_at);
                let first = sink.and_then(|index| exprs.get(index)).map(|e| Box::new(e.clone()));
                let args: Vec<ExprTree> = exprs[rest.min(exprs.len())..].to_vec();
                Ok(ExprTree {
                    span,
                    kind: ExprKind::Macro(Box::new(MacroExpr {
                        path,
                        leading_colon,
                        format,
                        first,
                        args,
                        tokens,
                        arguments_error: None,
                        from_expansion: false,
                        brace_delimited,
                    })),
                })
            }
            Err(e) => Ok(ExprTree {
                span,
                kind: ExprKind::Macro(Box::new(MacroExpr {
                    path,
                    leading_colon,
                    format: None,
                    first: None,
                    args: Vec::new(),
                    tokens,
                    arguments_error: Some(e),
                    from_expansion: false,
                    brace_delimited,
                })),
            }),
        }
    }

    // ---- patterns -----------------------------------------------------------

    /// One pattern, or the `A | B` chain of alternatives a single pattern may be.
    /// Every position that takes a pattern takes the chain, exactly as `syn`'s
    /// `Pat::parse_multi` does.
    fn pattern(&mut self) -> Result<PatTree, Refusal> {
        let start = self.pos;
        let first = self.pattern_single()?;
        if !self.at_punct("|") {
            return Ok(first);
        }
        let mut alternatives = vec![first];
        while self.eat_punct("|") {
            alternatives.push(self.pattern_single()?);
        }
        Ok(PatTree::Or { alternatives, span: self.span_from(start) })
    }

    /// Whether the pattern a binding mode at `at` fronts is a name it may bind:
    /// `mut x`, `ref mut x`, and `mut x @ P` are, and `mut (a, b)`, `mut _`,
    /// `mut S { x }` and `mut Some(x)` are the shapes rustc refuses. A name
    /// followed by `{`, `(`, `::` or `!` is a struct, tuple-struct, path or macro
    /// pattern rather than a binding, so the mode has no name to attach to.
    fn mode_fronts_a_binding(&self, at: usize) -> bool {
        let mut at = at;
        if self.tokens.get(at).is_some_and(|t| t.kind == Kind::Ident && self.text(*t) == "mut") {
            at += 1;
        }
        let Some(name) = self.tokens.get(at) else { return false };
        if name.kind != Kind::Ident || self.text(*name) == "_" {
            return false;
        }
        match self.tokens.get(at + 1) {
            Some(after) => !matches!(self.text(*after), "{" | "(" | "::" | "!"),
            None => true,
        }
    }

    /// The binding mode in front of a pattern's name: `mut`, `ref`, or `ref mut`,
    /// answering whether the binding is `mut` and — when it is `ref` — whether
    /// the reference it holds is mutable. A struct pattern's field writes it in
    /// two places, and both read it here: the long form `S { a: ref mut b }`
    /// takes it in front of the pattern after the colon, and the shorthand
    /// `S { ref mut a }` takes it in front of the field's own name.
    fn binding_mode(&mut self) -> (bool, Option<bool>) {
        let mut mutable = false;
        if self.at_kw("mut") {
            self.bump();
            mutable = true;
        }
        // `ref x` / `ref mut x`: the binding takes the place apart by reference
        // rather than taking the value out of it. The flag is read after the
        // optional `mut`, so `ref mut x` binds a mutable reference. The other
        // spelling, `mut ref x`, is read as the same binding here and refused by
        // the checker with the rest of `ref mut`; rustc refuses it earlier and by
        // name, `E0658`, because a mutable by-reference binding is experimental.
        let mut by_ref: Option<bool> = None;
        if self.at_kw("ref") {
            self.bump();
            let mut borrow_mut = false;
            if self.at_kw("mut") {
                self.bump();
                borrow_mut = true;
                // `syn` reads `ref mut x` as `by_ref` plus its own `mutability`
                // token, so the binding it hands over says both; a front end that
                // said `ref` only would make the two trees disagree on the `mut`,
                // which is the borrow's and not the binding's either way.
                mutable = true;
            }
            by_ref = Some(borrow_mut);
        }
        (mutable, by_ref)
    }

    fn pattern_single(&mut self) -> Result<PatTree, Refusal> {
        let start = self.pos;
        // `&P` / `&mut P`: a reference pattern. `mut` here is the reference's,
        // not the binding's (`&mut b` binds a value through a mutable reference),
        // so it is eaten before the inner pattern is read — otherwise `&mut b`
        // would parse as a reference over a mutable binding.
        //
        // `&&` is one token — the lexer reads the joint pair as it stands in the
        // source — so it opens two layers, and the `mut` that may follow it is the
        // inner reference's, exactly as it is when the two are written apart.
        if self.at_punct("&&") {
            let joint = self.bump();
            let mutable = self.eat_kw("mut");
            let pattern = self.pattern_single()?;
            // The inner layer starts at the second `&` — the joint token's last
            // byte — which is the span `syn` gives it.
            let hi = self.tokens[self.pos.saturating_sub(1)].hi;
            let inner = PatTree::Reference {
                pattern: Box::new(pattern),
                mutable,
                span: self.span_between(joint.lo.saturating_add(1), hi),
            };
            return Ok(PatTree::Reference { pattern: Box::new(inner), mutable: false, span: self.span_from(start) });
        }
        if self.at_punct("&") {
            self.bump();
            let mutable = self.eat_kw("mut");
            let pattern = self.pattern_single()?;
            return Ok(PatTree::Reference { pattern: Box::new(pattern), mutable, span: self.span_from(start) });
        }
        // `_` is lexed as an identifier (it is an identifier in the Rust grammar),
        // so the wildcard is matched by text, not as punctuation.
        if self.cur().kind == Kind::Ident && self.cur_text() == "_" {
            self.bump();
            return Ok(PatTree::Wild);
        }
        // `mut` and `ref` are binding modes: rustc attaches them to the name a
        // pattern binds, and a mode written in front of anything else is a
        // program it refuses — "`mut` must be attached to each individual
        // binding" — rather than a modifier it drops. Read before the mode is
        // taken, because once taken the two are one binding.
        if self.at_kw("mut") || self.at_kw("ref") {
            if !self.mode_fronts_a_binding(self.pos) {
                return Err(Refusal {
                    span: self.tok_span(self.cur()),
                    message: "`mut` or `ref` must be attached to each individual binding".to_owned(),
                });
            }
        }
        let (mutable, by_ref) = self.binding_mode();
        let literal_start = self.pos;
        // `-1`: a negated literal is one literal in a pattern, exactly as rustc
        // reads it. A `-` before anything else stays a pattern this layer does
        // not read and is named below.
        let negative = self.at_punct("-")
            && self.tokens.get(self.pos + 1).is_some_and(|next| next.kind == Kind::Int);
        if negative {
            self.bump();
        }
        let tok = self.cur();
        if matches!(tok.kind, Kind::Int | Kind::Byte | Kind::Char | Kind::Str | Kind::RawStr) {
            self.bump();
            let literal = match tok.kind {
                Kind::Int => match parse_int(self.text(tok)) {
                    Ok((value, suffix)) => {
                        let value = if negative { -value.get() } else { value.get() };
                        // A negated literal's span is the sign and the digits: `syn`
                        // reads `-1` as one literal, and a tree whose span began at
                        // the digit would answer a different line for it.
                        let span = match negative {
                            true => self.span_from(literal_start),
                            false => self.tok_span(tok),
                        };
                        PatTree::Literal(ExprTree { span, kind: ExprKind::Int { value: value.into(), suffix } })
                    }
                    Err(_) => PatTree::Unsupported { what: format!("the integer literal `{}`", self.text(tok)), span: self.tok_span(tok) },
                },
                // `b'x'` is the `u8` literal it is everywhere else, so the pattern
                // is the integer one and the checker matches it as that `u8`.
                Kind::Byte => match parse_byte(self.text(tok)) {
                    Ok(byte) => PatTree::Literal(ExprTree {
                        span: self.tok_span(tok),
                        kind: ExprKind::Int { value: (byte as i128).into(), suffix: Some(IntTy::U8) },
                    }),
                    Err(_) => PatTree::Unsupported { what: format!("the byte literal `{}`", self.text(tok)), span: self.tok_span(tok) },
                },
                Kind::Char => match parse_char(self.text(tok)) {
                    Ok(c) => PatTree::Literal(ExprTree { span: self.tok_span(tok), kind: ExprKind::Char(c) }),
                    Err(_) => PatTree::Unsupported { what: format!("the pattern `{}`", self.text(tok)), span: self.tok_span(tok) },
                },
                // `"text"`: the value is the text's own bytes, which the checker
                // compares against a `&str` scrutinee the same way the `==`
                // operator compares two of them. A raw spelling is the same
                // literal with a different escape rule, so both arrive here.
                Kind::Str => match unescape_str(inner_of(self.text(tok), 1)) {
                    Ok(value) => PatTree::Literal(ExprTree { span: self.tok_span(tok), kind: ExprKind::Str(value) }),
                    Err(_) => PatTree::Unsupported { what: format!("the pattern `{}`", self.text(tok)), span: self.tok_span(tok) },
                },
                Kind::RawStr => match raw_str_value(self.text(tok)) {
                    Ok(value) => PatTree::Literal(ExprTree { span: self.tok_span(tok), kind: ExprKind::Str(value) }),
                    Err(_) => PatTree::Unsupported { what: format!("the pattern `{}`", self.text(tok)), span: self.tok_span(tok) },
                },
                _ => PatTree::Unsupported { what: format!("the pattern `{}`", self.text(tok)), span: self.tok_span(tok) },
            };
            if let Some(range) = self.range_tail(literal_start, Some(literal.clone()))? {
                return Ok(range);
            }
            return Ok(literal);
        }
        if tok.kind == Kind::Ident && (self.text(tok) == "true" || self.text(tok) == "false") {
            self.bump();
            let v = self.text(tok) == "true";
            return Ok(PatTree::Literal(ExprTree { span: self.tok_span(tok), kind: ExprKind::Bool(v) }));
        }
        if self.at_punct("-") {
            return Ok(PatTree::Unsupported { what: "a negated pattern bound that is not an integer literal".to_owned(), span: self.tok_span(self.cur()) });
        }
        if self.at_punct("..") || self.at_punct("..=") {
            let start = self.pos;
            if let Some(range) = self.range_tail(start, None)? {
                return Ok(range);
            }
        }
        if self.at_open(Delim::Bracket) {
            return self.slice_pattern();
        }
        // A tuple pattern: the elements in order, exactly as `syn`'s
        // `Pat::Tuple` arm builds them (a `..` rest is the `Unsupported` the
        // syn fallback names). `for_expr` re-reads a leading paren head
        // itself, since a `(k, v)` there is a pair binding.
        if self.at_open(Delim::Paren) {
            let start = self.pos;
            self.bump();
            let mut elems = Vec::new();
            // A comma is what makes the parentheses a tuple: `(x)` and `(A | B)`
            // are the pattern inside them, which is how `syn` reads `Pat::Paren`
            // and why rustc asks for the parentheses around a `let`'s or-pattern.
            let mut comma = false;
            while !self.at_close(Delim::Paren) {
                if self.at_rest() {
                    let tok = self.bump();
                    elems.push(PatTree::Unsupported { what: "the pattern `..`".to_owned(), span: self.tok_span(tok) });
                } else {
                    elems.push(self.pattern()?);
                }
                comma = false;
                if !self.eat_punct(",") { break; }
                comma = true;
            }
            self.expect_close(Delim::Paren)?;
            let span = self.span_from(start);
            if elems.len() == 1 && !comma {
                if let Some(only) = elems.pop() {
                    return Ok(only);
                }
            }
            return Ok(PatTree::Tuple { elems, span });
        }
        let path_start = self.pos;
        let (segments, _leading, path_span) = self.pattern_path()?;
        // A path bound of a range (`MIN..=MAX`) is read as the written pattern so
        // the refusal names the bound that is not a literal rather than the range.
        let bound = PatTree::Unsupported { what: format!("the pattern `{}`", segments.join("::")), span: path_span };
        if let Some(range) = self.range_tail(path_start, Some(bound))? {
            return Ok(range);
        }
        if self.at_open(Delim::Paren) {
            self.bump();
            let mut args = Vec::new();
            let mut rest = None;
            while !self.at_close(Delim::Paren) {
                // `P(a, ..)` / `P(a, .., b)`: a run of fields the pattern leaves
                // out, counted in the fields bound before it. `P(..b'7')` is a
                // range, so the rest is the one that stands alone.
                if self.at_rest() {
                    self.bump();
                    rest = Some(args.len());
                } else {
                    args.push(self.pattern()?);
                }
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_close(Delim::Paren)?;
            return Ok(PatTree::Variant { path: segments, path_span, args, parens: true, rest });
        }
        if self.at_open(Delim::Brace) {
            self.bump();
            let mut fields = Vec::new();
            let mut rest = false;
            while !self.at_close(Delim::Brace) {
                if self.at_punct("..") {
                    self.bump();
                    rest = true;
                    self.eat_punct(",");
                    break;
                }
                // `#[cfg]` in front of a field decides whether the field is written
                // at all, and rustc reads the dropped one as absent rather than as
                // a wildcard: `proc-macro2`'s `fallback.rs` writes both arms of one
                // `Literal` field gated on `wrap_proc_macro`, and a build that kept
                // both bound the field twice. A `cfg_attr` this parser cannot read
                // still hands the body back; an attribute that survives the run is
                // refused by name, because rustc has no use for one there either.
                let field_start = self.pos;
                let gate = self.gated_attributes()?;
                if gate.foreign {
                    return Err(Refusal {
                        span: self.span_from(field_start),
                        message: "an attribute on a struct pattern field".to_owned(),
                    });
                }
                // The binding mode belongs to the shorthand and is written in
                // front of the field's own name, exactly as it is written in
                // front of the name the long form binds: `S { mut a }` binds
                // `a` mutably and `S { ref mut a }` binds a mutable reference
                // to it.
                let (mutable, by_ref) = self.binding_mode();
                let fname_tok = self.cur();
                let fname = self.expect_ident()?.to_owned();
                let mut p = if self.eat_punct(":") {
                    // A field that is renamed reads its pattern after the
                    // colon, and the modifier is the *pattern's*, not the
                    // field's: rustc refuses `S { ref mut a: b }` and asks for
                    // the modifier after the colon rather than reading the
                    // written one as a prefix of the member.
                    if mutable || by_ref.is_some() {
                        return Err(Refusal {
                            span: self.span_from(field_start),
                            message: "a binding mode in front of a struct pattern field that is renamed".to_owned(),
                        });
                    }
                    self.pattern()?
                } else {
                    PatTree::Binding { name: fname.clone(), mutable, by_ref, span: self.tok_span(fname_tok) }
                };
                if let Some((attr, span)) = &gate.refused_attr {
                    p = PatTree::Unsupported { what: crate::pattern_attr_refusal(attr), span: *span };
                }
                if !gate.gated_out {
                    fields.push((fname, p));
                }
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_close(Delim::Brace)?;
            return Ok(PatTree::Struct { path: segments, path_span, fields, rest });
        }
        if self.at_punct("@") {
            if segments.len() != 1 || segments[0].contains("::") {
                return Err(self.unexpected("a pattern"));
            }
            self.bump();
            // `name @ P`: the whole value is bound to `name` and `P` is matched
            // against it, so `P` is read by the same parse any other pattern
            // takes — a parenthesised or-pattern (`ch @ ('\n' | '\r')`), a tuple,
            // a range. A `rest @ ..` inside a slice is read by `slice_pattern`,
            // which sees the `..` before this point.
            let sub = self.pattern()?;
            // The span is the whole `name @ sub`, as the `syn` front end's is:
            // the two trees must agree on every span they carry.
            let hi = self.tokens[self.pos.saturating_sub(1)].hi;
            let span = self.span_between(path_span.lo, hi);
            let name = segments.into_iter().next().unwrap_or_default();
            return Ok(PatTree::At { name, mutable, by_ref, pattern: Box::new(sub), span });
        }
        if segments.len() == 1 && !segments[0].contains("::") {
            let name = segments.into_iter().next().unwrap();
            return Ok(PatTree::Binding { name, mutable, by_ref, span: path_span });
        }
        Ok(PatTree::Variant { path: segments, path_span, args: Vec::new(), parens: false, rest: None })
    }

    /// `lo ..= hi` / `lo .. hi`: a range pattern. `start` is where the pattern
    /// began and `lo` is its lower bound when that was a literal; either end may
    /// be absent — `..=5`, `..5` and `0..` — and the checker reads the absent one
    /// as the type's own first or last value.
    fn range_tail(&mut self, start: usize, lo: Option<PatTree>) -> Result<Option<PatTree>, Refusal> {
        if !self.at_punct("..") && !self.at_punct("..=") {
            return Ok(None);
        }
        let inclusive = self.at_punct("..=");
        self.bump();
        let lo = lo.map(Box::new);
        let bound_start = self.pos;
        let negative = self.at_punct("-") && self.tokens.get(self.pos + 1).is_some_and(|next| next.kind == Kind::Int);
        if negative {
            self.bump();
        }
        let tok = self.cur();
        let hi = match tok.kind {
            Kind::Int => match parse_int(self.text(tok)) {
                Ok((value, suffix)) => {
                    self.bump();
                    let value = if negative { -value.get() } else { value.get() };
                    let span = match negative {
                        true => self.span_from(bound_start),
                        false => self.tok_span(tok),
                    };
                    PatTree::Literal(ExprTree { span, kind: ExprKind::Int { value: value.into(), suffix } })
                }
                Err(_) => {
                    self.bump();
                    PatTree::Unsupported { what: format!("the integer literal `{}`", self.text(tok)), span: self.tok_span(tok) }
                }
            },
            Kind::Byte => match parse_byte(self.text(tok)) {
                Ok(byte) => {
                    self.bump();
                    PatTree::Literal(ExprTree {
                        span: self.tok_span(tok),
                        kind: ExprKind::Int { value: (byte as i128).into(), suffix: Some(IntTy::U8) },
                    })
                }
                Err(_) => {
                    self.bump();
                    PatTree::Unsupported { what: format!("the byte literal `{}`", self.text(tok)), span: self.tok_span(tok) }
                }
            },
            Kind::Char => match parse_char(self.text(tok)) {
                Ok(c) => {
                    self.bump();
                    PatTree::Literal(ExprTree { span: self.tok_span(tok), kind: ExprKind::Char(c) })
                }
                Err(_) => {
                    self.bump();
                    PatTree::Unsupported { what: format!("the pattern `{}`", self.text(tok)), span: self.tok_span(tok) }
                }
            },
            // A bound that names a constant is a range pattern this build does not
            // type: rustc resolves it as a `const`, and the checker reads only
            // literals here. The path is consumed with the rest so the refusal is
            // about the range and not about the token after it.
            Kind::Ident if tok.kind == Kind::Ident => {
                let _ = self.pattern_path()?;
                return Ok(Some(PatTree::Unsupported { what: "a range pattern whose bound names a constant".to_owned(), span: self.span_from(start) }));
            }
            _ => {
                let span = self.span_from(start);
                match lo {
                    // `0..`: the type's own last value is the upper end.
                    Some(lo) => return Ok(Some(PatTree::Range { lo: Some(lo), hi: None, inclusive, span })),
                    // `..` names no bound at all, which rustc refuses outside a
                    // tuple, a tuple struct and a slice.
                    None => {
                        return Ok(Some(PatTree::Unsupported {
                            what: "a range pattern with neither bound (`..` is a rest, not a pattern)".to_owned(),
                            span,
                        }))
                    }
                }
            }
        };
        let span = self.span_from(start);
        Ok(Some(PatTree::Range { lo, hi: Some(Box::new(hi)), inclusive, span }))
    }

    /// The end of a range this layer refuses: the token a reader would call the
    /// upper bound, consumed so the refusal covers the whole range.
    fn skip_range_end(&mut self) -> Result<(), Refusal> {
        let tok = self.cur();
        if matches!(tok.kind, Kind::Int | Kind::Char | Kind::Byte | Kind::Str | Kind::RawStr) {
            self.bump();
        } else if tok.kind == Kind::Ident {
            let _ = self.pattern_path()?;
        }
        Ok(())
    }

    fn pattern_path(&mut self) -> Result<(Vec<String>, bool, Span), Refusal> {
        let start = self.pos;
        let mut segments = Vec::new();
        let mut leading = false;
        if self.at_punct("::") {
            self.bump();
            leading = true;
            segments.push("::".to_owned());
        }
        segments.push(self.expect_ident()?.to_owned());
        while self.at_punct("::") && self.tok(1).kind == Kind::Ident {
            self.bump();
            segments.push(self.expect_ident()?.to_owned());
        }
        Ok((segments, leading, self.span_from(start)))
    }

    fn slice_pattern(&mut self) -> Result<PatTree, Refusal> {
        let start = self.pos;
        self.bump(); // [
        let mut elems = Vec::new();
        let mut rest = None;
        let mut bound = None;
        while !self.at_close(Delim::Bracket) {
            if self.at_rest() {
                self.bump();
                if rest.is_some() {
                    return Err(self.unexpected("`]`"));
                }
                rest = Some(elems.len());
            } else if self.cur().kind == Kind::Ident && self.tok(1).kind == Kind::Punct && self.text(self.tok(1)) == "@" {
                // `rest @ ..`: the elided run bound to a name. Any other subpattern
                // is a binding of part of a pattern this build has no value for, so
                // the body is left for the `syn` front end to refuse by name.
                let name_token = self.cur();
                let name = self.expect_ident()?.to_owned();
                // The binding's span is the name's, as the `syn` front end's is:
                // the two trees must agree on every span they carry.
                let name_span = self.tok_span(name_token);
                self.bump(); // @
                if !self.at_punct("..") || rest.is_some() {
                    return Err(self.unexpected("`]`"));
                }
                self.bump();
                rest = Some(elems.len());
                bound = Some(crate::SliceRest { name, mutable: false, span: name_span });
            } else {
                elems.push(self.pattern()?);
            }
            if !self.eat_punct(",") {
                break;
            }
        }
        self.expect_close(Delim::Bracket)?;
        Ok(PatTree::Slice { elems, rest, bound, span: self.span_from(start) })
    }

    // ---- types --------------------------------------------------------------

    fn ty(&mut self) -> Result<TySrc, Refusal> {
        // `&&T` is `&(&T)`, which is the tree `syn` gives the spelling: the lexer
        // reads the joint pair as one token, so this arm opens both layers itself
        // and hands the inner one on as a lone `&` would. A `mut` written after the
        // pair is the inner reference's — rustc reads `&&mut T` as a shared
        // reference over a mutable one, not the other way round.
        if self.at_punct("&&") {
            self.bump();
            let of = self.ref_ty()?;
            return Ok(TySrc::Ref { mutable: false, of: Box::new(of) });
        }
        if self.at_punct("&") {
            self.bump();
            return self.ref_ty();
        }
        if self.at_punct("*") {
            self.bump();
            let mutable = if self.eat_kw("mut") {
                true
            } else {
                let _ = self.eat_kw("const");
                false
            };
            let of = self.ty()?;
            return Ok(TySrc::Ptr { mutable, of: Box::new(of) });
        }
        if self.at_punct("!") {
            self.bump();
            return Ok(TySrc::Never);
        }
        if self.at_open(Delim::Paren) {
            self.bump();
            if self.at_close(Delim::Paren) {
                self.bump();
                return Ok(TySrc::Unit);
            }
            let first = self.ty()?;
            if self.eat_punct(",") {
                let mut elems = vec![first];
                loop {
                    if self.at_close(Delim::Paren) {
                        break;
                    }
                    elems.push(self.ty()?);
                    if !self.eat_punct(",") {
                        break;
                    }
                }
                self.expect_close(Delim::Paren)?;
                return Ok(TySrc::Tuple(elems));
            }
            self.expect_close(Delim::Paren)?;
            return Ok(first);
        }
        if self.at_open(Delim::Bracket) {
            self.bump();
            let elem = self.ty()?;
            // A bare `[T]` has no length, and the places one stands are a
            // `&[T]`'s and a `Box<[T]>`'s pointee: both read the slice's own
            // pair, which is the shape `syn` gives this spelling too. It is still
            // the unsized spelling — `bare` is what a slot needing a size refuses.
            if self.at_close(Delim::Bracket) {
                self.bump();
                return Ok(TySrc::Slice { mutable: false, bare: true, of: Box::new(elem) });
            }
            self.expect_punct(";")?;
            let len = self.array_len()?;
            self.expect_close(Delim::Bracket)?;
            return Ok(TySrc::Array { elem: Box::new(elem), len });
        }
        // `unsafe fn(..)`: the safety is part of the pointer's type, so it is read
        // here rather than left to the `syn` fallback.
        let unsafety = self.at_kw("unsafe") && self.tok(1).kind == Kind::Ident && self.text(self.tok(1)) == "fn";
        if unsafety {
            self.bump();
        }
        if self.at_kw("fn") {
            self.bump();
            self.expect_open(Delim::Paren)?;
            let mut params = Vec::new();
            while !self.at_close(Delim::Paren) {
                params.push(self.ty()?);
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_close(Delim::Paren)?;
            let ret = if self.eat_punct("->") { Box::new(self.ty()?) } else { Box::new(TySrc::Unit) };
            return Ok(TySrc::Fn { unsafety, params, ret });
        }
        if self.at_kw("dyn") {
            self.bump();
            let (segments, _l, _s) = self.pattern_path()?;
            // `dyn IterTrait<'a, T, Item = &'a mut T>`: the trait's own argument
            // list, lifetimes erased, type arguments read as types and an
            // associated-type binding read as a name beside `=` — the same three
            // the `syn` front end reads out of `PathArguments::AngleBracketed`.
            let mut args = Vec::new();
            let mut bindings = Vec::new();
            if self.at_punct("<") {
                self.bump();
                while !self.at_close_angle() && !self.at_eof() {
                    if self.cur().kind == Kind::Lifetime {
                        self.bump();
                    } else if self.cur().kind == Kind::Ident
                        && self.tok(1).kind == Kind::Punct
                        && self.text(self.tok(1)) == "="
                    {
                        let name = self.expect_ident()?.to_owned();
                        self.bump();
                        bindings.push((name, self.ty()?));
                    } else if self.at_open(Delim::Brace) || self.starts_const_arg() {
                        args.push(self.const_arg()?);
                    } else {
                        args.push(self.ty()?);
                    }
                    if !self.eat_punct(",") {
                        break;
                    }
                }
                self.expect_close_angle()?;
            }
            // `dyn Trait + Send + 'a`: the bounds beside the object trait, read
            // exactly as the `syn` front end reads them. `?Trait` beside a bound
            // is left for the `syn` fallback to refuse in one wording.
            let mut bounds = Vec::new();
            while self.at_punct("+") {
                self.bump();
                if self.cur().kind == Kind::Lifetime {
                    let lifetime = self.bump();
                    let text = self.text(lifetime);
                    bounds.push(DynBound::Lifetime(text.trim_start_matches('\'').to_owned()));
                    continue;
                }
                if self.at_punct("?") {
                    return Err(Refusal {
                        span: self.tok_span(self.cur()),
                        message: "a `?Trait` bound on a trait object".to_owned(),
                    });
                }
                let (path, _l, _s) = self.pattern_path()?;
                bounds.push(DynBound::Trait(path));
            }
            return Ok(TySrc::Dyn(Box::new(crate::DynTy { path: segments, args, bounds, bindings })));
        }
        if self.at_kw("impl") {
            // One bare bound, as `dyn` reads one: a richer `impl Trait + …`
            // leaves its `+` ahead of the cursor and the enclosing parse
            // refuses into the `syn` fallback, which is where signatures
            // (the only place `impl Trait` may stand) are read anyway.
            self.bump();
            let (segments, _l, _s) = self.pattern_path()?;
            return Ok(TySrc::ImplTrait { bounds: vec![crate::BoundTree::Trait(segments.join("::"))] });
        }
        if self.at_punct("<") {
            return self.qualified_ty();
        }
        self.path_ty()
    }

    /// One reference's own spelling, after its `&` has been read: the `mut`, a
    /// slice's brackets, or the pointee. [`Parser::ty`] enters it once for `&T` and
    /// once for the second layer of `&&T`, whose `&` shares the first one's token.
    fn ref_ty(&mut self) -> Result<TySrc, Refusal> {
        let mutable = self.eat_kw("mut");
        if self.at_open(Delim::Bracket) {
            self.bump();
            let elem = self.ty()?;
            self.expect_close(Delim::Bracket)?;
            return Ok(TySrc::Slice { mutable, bare: false, of: Box::new(elem) });
        }
        let of = self.ty()?;
        Ok(TySrc::Ref { mutable, of: Box::new(of) })
    }

    fn qualified_ty(&mut self) -> Result<TySrc, Refusal> {
        self.expect_punct("<")?;
        let self_ty = self.ty()?;
        if !self.eat_kw("as") {
            return Ok(TySrc::Unsupported("the type `<…>`".to_owned()));
        }
        let (trait_path, _l, _s) = self.pattern_path()?;
        // `Tr<u8>`: the trait applied to arguments, which select the impl row the
        // binding is read from. Lifetimes are erased here as they are everywhere
        // else, and a list that held only those names no argument at all.
        let mut trait_args = Vec::new();
        if self.at_punct("<") {
            self.bump();
            while !self.at_close_angle() && !self.at_eof() {
                if self.cur().kind == Kind::Lifetime {
                    self.bump();
                } else {
                    trait_args.push(self.ty()?);
                }
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_close_angle()?;
        }
        self.expect_close_angle()?;
        if !self.eat_punct("::") {
            return Ok(TySrc::Unsupported("the type `<…>`".to_owned()));
        }
        let name = self.expect_ident()?.to_owned();
        Ok(TySrc::Qualified(Box::new(crate::QualifiedTy { self_ty: Box::new(self_ty), trait_path, trait_args, name })))
    }

    fn path_ty(&mut self) -> Result<TySrc, Refusal> {
        let start = self.pos;
        let (segments, leading, _span) = self.pattern_path()?;
        if self.at_punct("!") {
            return self.type_macro(start);
        }
        let mut args: Option<Vec<TySrc>> = None;
        if self.at_punct("<") {
            self.bump();
            let mut list = Vec::new();
            while !self.at_close_angle() && !self.at_eof() {
                if self.cur().kind == Kind::Lifetime {
                    self.bump();
                } else if self.at_open(Delim::Brace) || self.starts_const_arg() {
                    // The same argument list a turbofish writes, read the same
                    // way: `let a: Arr<3>` names a const argument, and reading
                    // the slot as a type would refuse a spelling `syn` parses.
                    list.push(self.const_arg()?);
                } else {
                    list.push(self.ty()?);
                }
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_close_angle()?;
            args = Some(list);
        }
        if let Some(args) = args {
            // A qualified name applied to arguments (`q::A<u8>`) is the same
            // shape as a bare one, with the whole path as the name: this is
            // what the item-signature parser keeps for the same spelling, and
            // resolution walks it from the module the body is in. A leading
            // `::` is kept in the name as the root marker `pattern_path`
            // pushes, so a `$crate` path expanding to `::dep::A<u8>` names the
            // crate rather than a module of the caller's that shares the name.
            let name = match (leading, segments.len()) {
                (true, _) => format!("::{}", segments[1..].join("::")),
                (false, 1) => segments[0].clone(),
                (false, _) => segments.join("::"),
            };
            if !args.is_empty() {
                return Ok(TySrc::App { name, args });
            }
            // A list that held only lifetimes erases to no argument list at all.
            if segments.len() == 1 && !leading {
                return Ok(named_ty(&segments[0]));
            }
            return Ok(TySrc::Path(segments));
        }
        if segments.len() == 1 && !leading {
            return Ok(named_ty(&segments[0]));
        }
        Ok(TySrc::Path(segments))
    }

    /// A macro invocation in type position (`Ty![u]`). The `syn` front end
    /// carries it as the `Unsupported` spelling `quote!` renders, and the
    /// expansion pass replaces it where the macro is in scope; this names the
    /// same spelling through `proc_macro2`, so the two trees compare equal.
    fn type_macro(&mut self, start: usize) -> Result<TySrc, Refusal> {
        use std::str::FromStr as _;
        self.bump(); // !
        let delim = match self.cur().kind {
            Kind::Open(d) => d,
            _ => return Err(self.unexpected("a macro delimiter")),
        };
        self.bump();
        let mut depth = 1usize;
        while !self.at_eof() {
            match self.cur().kind {
                Kind::Open(_) => {
                    depth += 1;
                    self.bump();
                }
                Kind::Close(_) => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    self.bump();
                }
                _ => {
                    self.bump();
                }
            }
        }
        self.expect_close(delim)?;
        let written = self.slice_between(self.tokens[start].lo, self.tokens[self.pos - 1].hi);
        let rendered = proc_macro2::TokenStream::from_str(written)
            .map(|tokens| tokens.to_string())
            .unwrap_or_else(|_| written.to_owned());
        Ok(TySrc::Unsupported(format!("the type `{rendered}`")))
    }

    fn array_len(&mut self) -> Result<ArrayLen, Refusal> {
        if self.cur().kind == Kind::Int {
            let t = self.bump();
            if let Ok((value, None)) = parse_int(self.text(t)) {
                if value.get() >= 0 {
                    return Ok(ArrayLen::Lit(value.get() as u64));
                }
            }
            return Ok(ArrayLen::Expr(Box::new(ExprTree {
                span: self.tok_span(t),
                kind: ExprKind::Unsupported(format!("the integer literal `{}`", self.text(t))),
            })));
        }
        let start = self.pos;
        // A bare name, or a two-segment associated-constant path, or a longer
        // constant expression. A length written as an `if` (`[u64; if C { 0 } else
        // { 4 }]`) or a block is an expression, and `if` is lexed as an identifier, so
        // reading it as a path first leaves the parser at its condition.
        let save = self.pos;
        if self.cur().kind == Kind::Ident && !self.at_kw("if") {
            let (segments, leading, _span) = self.pattern_path()?;
            if segments.len() == 1 && !leading {
                return Ok(ArrayLen::Param(segments[0].clone()));
            }
            if segments.len() == 2 && !leading {
                let head = segments[0].clone();
                let name = segments[1].clone();
                if matches!(head.as_str(), "crate" | "self" | "super") {
                    let span = self.span_from(start);
                    return Ok(ArrayLen::Expr(Box::new(ExprTree {
                        span,
                        kind: ExprKind::Path(Box::new(PathExpr { segments, type_args: Vec::new(), span, qualifier_type_args: Vec::new() })),
                    })));
                }
                let self_ty = if head == "Self" { TySrc::Named("Self".to_owned()) } else { named_ty(&head) };
                return Ok(ArrayLen::Assoc(Box::new(crate::ArrayAssoc { self_ty: Box::new(self_ty), trait_path: None, name })));
            }
        }
        // Rewind and parse a full constant expression.
        self.pos = save;
        let mut e = self.binary(1)?;
        dummy_spans(&mut e);
        Ok(ArrayLen::Expr(Box::new(e)))
    }
}

// ---- small helpers ----------------------------------------------------------

#[derive(Clone, Copy)]
enum AssignOp {
    Assign,
    Compound(BinOp),
}

fn single_binding(pat: &PatTree) -> Option<(String, Span, bool)> {
    match pat {
        PatTree::Binding { name, mutable, span, .. } => Some((name.clone(), *span, *mutable)),
        _ => None,
    }
}

/// A `PatTree::Binding` is the plain binding shape, so an annotated `let` on one is
/// a [`LetStmt`]; every other pattern routes to [`LetPatStmt`].
fn pat_is_pattern(pat: &PatTree) -> bool {
    !matches!(pat, PatTree::Binding { .. })
}

fn field_name_text(field: &FieldName) -> String {
    match field {
        FieldName::Named(n) => n.clone(),
        FieldName::Index(i) => i.to_string(),
    }
}

fn named_ty(name: &str) -> TySrc {
    if let Some(int) = IntTy::from_name(name) {
        return TySrc::Int(int);
    }
    if let Some(float) = FloatTy::from_name(name) {
        return TySrc::Float(float);
    }
    match name {
        "bool" => TySrc::Bool,
        "char" => TySrc::Char,
        "str" => TySrc::Str,
        _ => TySrc::Named(name.to_owned()),
    }
}

/// The place a left-side expression denotes: a base name, leading `*` derefs, and a
/// chain of field projections — the same shape the `syn` path's `place_tree` reads.
fn place_of(e: &ExprTree) -> Option<PlaceTree> {
    let mut derefs = 0u32;
    let mut fields: Vec<FieldName> = Vec::new();
    let mut cursor = e;
    while let ExprKind::Unary(UnOp::Deref, inner) = &cursor.kind {
        derefs += 1;
        cursor = inner;
    }
    loop {
        match &cursor.kind {
            ExprKind::Path(p) if p.segments.len() == 1 => {
                fields.reverse();
                return Some(PlaceTree { base: p.segments[0].clone(), base_span: p.span, type_args: p.type_args.clone(), derefs, fields, span: e.span });
            }
            ExprKind::Unary(UnOp::Deref, inner) if fields.is_empty() => {
                derefs += 1;
                cursor = inner;
            }
            ExprKind::Field(f) => {
                fields.push(f.field.clone());
                cursor = &f.base;
            }
            _ => return None,
        }
    }
}

/// Whether a field chain bottoms out in an index (`a[i].f`), mirroring the syn
/// path's `field_base_is_index`.
fn field_base_is_index(e: &ExprTree) -> bool {
    let mut cursor = e;
    while let ExprKind::Field(f) = &cursor.kind {
        cursor = &f.base;
    }
    matches!(cursor.kind, ExprKind::Index { .. })
}

/// Render a place the way `quote!` spells the syn tree in the compound-assignment
/// refusal: `slots [index_of ()]` for an index of a call.
fn render_place(e: &ExprTree) -> String {
    match &e.kind {
        ExprKind::Path(p) => p.segments.join(" :: "),
        ExprKind::Field(f) => {
            let name = match &f.field {
                FieldName::Named(n) => n.clone(),
                FieldName::Index(i) => i.to_string(),
            };
            format!("{} . {}", render_place(&f.base), name)
        }
        ExprKind::Index { base, index } => format!("{} [{}]", render_place(base), render_place(index)),
        ExprKind::Call(c) => format!(
            "{} ({})",
            c.callee.join(" :: "),
            c.args.iter().map(render_place).collect::<Vec<_>>().join(" , ")
        ),
        ExprKind::Unary(UnOp::Deref, inner) => format!("* {}", render_place(inner)),
        ExprKind::Int { value, .. } => format!("{value}"),
        ExprKind::Str(s) => format!("\"{s}\""),
        ExprKind::Bool(b) => b.to_string(),
        _ => "…".to_owned(),
    }
}

/// Whether this expression is block-like in the grammar's sense: an `if`, a
/// `match`, a loop, a `for`, an `unsafe` block, or a bare block. Such a primary
/// ends the enclosing expression in the `syn` grammar; no infix attaches.
fn is_block_like(e: &ExprTree) -> bool {
    matches!(e.kind, ExprKind::If(_) | ExprKind::Match(_) | ExprKind::While(_) | ExprKind::Loop(_) | ExprKind::For(_) | ExprKind::Block(_) | ExprKind::Unsafe(_))
}

/// Whether reading this expression twice is the same as reading it once — mirrors
/// the `syn` path's `side_effect_free`.
fn expr_side_effect_free(e: &ExprTree) -> bool {
    match &e.kind {
        ExprKind::Int { .. } | ExprKind::Float { .. } | ExprKind::Bool(_) | ExprKind::Char(_) | ExprKind::Str(_) | ExprKind::ByteStr(_) => true,
        ExprKind::Path(_) => true,
        ExprKind::Field(f) => expr_side_effect_free(&f.base),
        ExprKind::Index { base, index } => expr_side_effect_free(base) && expr_side_effect_free(index),
        ExprKind::Cast(c) => expr_side_effect_free(&c.value),
        ExprKind::Unary(UnOp::Deref, inner) => expr_side_effect_free(inner),
        _ => false,
    }
}

/// Reset every span in a constant expression to [`Span::DUMMY`] — how the `syn`
/// path builds an array length's expression.
fn dummy_spans(e: &mut ExprTree) {
    e.span = Span::DUMMY;
    match &mut e.kind {
        ExprKind::Unary(_, a) | ExprKind::Try(a) | ExprKind::Return(Some(a)) => dummy_spans(a),
        ExprKind::Binary(_, a, b) => {
            dummy_spans(a);
            dummy_spans(b);
        }
        ExprKind::Call(c) => {
            c.callee_span = Span::DUMMY;
            for a in &mut c.args {
                dummy_spans(a);
            }
        }
        ExprKind::Cast(c) => dummy_spans(&mut c.value),
        ExprKind::Path(p) => p.span = Span::DUMMY,
        ExprKind::If(i) => {
            dummy_spans(&mut i.cond);
            dummy_body_spans(&mut i.then);
            if let Some(otherwise) = &mut i.otherwise {
                dummy_spans(otherwise);
            }
        }
        ExprKind::Block(body) => dummy_body_spans(body),
        _ => {}
    }
}

/// The same blanking for a body an expression carries (`if c { … } else { … }` in an
/// array length): the statements and the tail, since the syn front end builds those
/// with no spans at all.
fn dummy_body_spans(body: &mut BodyTree) {
    for stmt in &mut body.stmts {
        stmt.span = Span::DUMMY;
        match &mut stmt.form {
            StmtForm::Expr(e) => dummy_spans(e),
            StmtForm::Let(l) => {
                l.name_span = Span::DUMMY;
                if let Some(init) = &mut l.init {
                    dummy_spans(init);
                }
            }
            _ => {}
        }
    }
    if let Some(tail) = &mut body.tail {
        dummy_spans(tail);
    }
}

// ---- literal parsing --------------------------------------------------------

fn parse_int(text: &str) -> Result<(crate::IntValue, Option<IntTy>), String> {
    let (digits, suffix) = split_suffix(text);
    let suffix = if suffix.is_empty() {
        None
    } else {
        match IntTy::from_name(suffix) {
            Some(ty) => Some(ty),
            None => return Err(format!("the integer literal `{text}`")),
        }
    };
    let clean: String = digits.chars().filter(|c| *c != '_').collect();
    let (radix, body) = if let Some(rest) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
        (16, rest)
    } else if let Some(rest) = clean.strip_prefix("0o").or_else(|| clean.strip_prefix("0O")) {
        (8, rest)
    } else if let Some(rest) = clean.strip_prefix("0b").or_else(|| clean.strip_prefix("0B")) {
        (2, rest)
    } else {
        (10, clean.as_str())
    };
    let value = u128::from_str_radix(body, radix).map_err(|_| format!("the integer literal `{text}`"))?;
    Ok((crate::IntValue::from_i128(value as i128), suffix))
}

fn parse_float(text: &str) -> Result<(f64, Option<FloatTy>), String> {
    let (digits, suffix) = split_suffix(text);
    let suffix = if suffix.is_empty() {
        None
    } else {
        match FloatTy::from_name(suffix) {
            Some(ty) => Some(ty),
            None => return Err(format!("the float literal `{text}`")),
        }
    };
    let clean: String = digits.chars().filter(|c| *c != '_').collect();
    let value: f64 = clean.parse().map_err(|_| format!("the float literal `{text}`"))?;
    Ok((value, suffix))
}

/// Split a numeric literal's digit part from its suffix (`1u64` → `1` / `u64`).
fn split_suffix(text: &str) -> (&str, &str) {
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && bytes[0] == b'0' && matches!(bytes[1], b'x' | b'X' | b'o' | b'O' | b'b' | b'B') {
        let mut i = 2;
        while i < bytes.len() && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
            i += 1;
        }
        return (&text[..i], &text[i..]);
    }
    let mut i = 0;
    let mut seen_dot = false;
    let mut seen_exp = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_digit() || b == b'_' {
            i += 1;
        } else if b == b'.' && !seen_dot && !seen_exp {
            seen_dot = true;
            i += 1;
        } else if (b == b'e' || b == b'E') && !seen_exp {
            let next = bytes.get(i + 1).copied();
            let signed = next == Some(b'+') || next == Some(b'-');
            let digit_after = if signed { bytes.get(i + 2).copied() } else { next };
            if digit_after.is_some_and(|c| c.is_ascii_digit()) {
                seen_exp = true;
                i += 1;
                if signed {
                    i += 1;
                }
            } else {
                break;
            }
        } else {
            break;
        }
    }
    (&text[..i], &text[i..])
}

fn parse_char(text: &str) -> Result<u32, String> {
    let inner = inner_of(text, 1);
    let value = unescape_str(inner)?;
    value.chars().next().map(|c| c as u32).ok_or_else(|| format!("the character literal `{text}`"))
}

fn parse_byte(text: &str) -> Result<u8, String> {
    let inner = inner_of(text, 2);
    let bytes = unescape_bytes(inner, "byte literal")?;
    match bytes.as_slice() {
        [] => Err("empty character literal".to_owned()),
        [byte] => Ok(*byte),
        _ => Err("character literal may only contain one codepoint".to_owned()),
    }
}

fn parse_byte_str(text: &str) -> Result<Vec<u8>, String> {
    let body = &text[1..]; // drop the `b`
    if let Some(raw) = body.strip_prefix('r') {
        // A raw byte string has no escapes at all: `br"\xff"` is the four bytes
        // `\`, `x`, `f`, `f`, which is what its text already is.
        return Ok(raw_string_inner(raw)?.into_bytes());
    }
    let inner = inner_of(body, 1);
    unescape_bytes(inner, "byte string literal")
}

/// A `b"…"` or `b'…'` body read as **bytes**: `\xNN` is the one byte with that
/// value for every `NN` in 0x00..=0xFF. A `"…"` literal reads the same escape as
/// the codepoint `U+00NN` and writes its UTF-8, which is right for a `str` and
/// wrong for a byte string — `b"\xff"` is one byte, not `C3 BF` — so the two
/// kinds do not share a decoder.
///
/// `kind` names the literal a refusal belongs to, because rustc's sentence for a
/// non-ASCII character names it (`byte string literal`, `byte literal`); the rest
/// of the sentences are rustc's own words for both.
fn unescape_bytes(inner: &str, kind: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            if !c.is_ascii() {
                return Err(format!("non-ASCII character in {kind}"));
            }
            out.push(c as u8);
            continue;
        }
        let Some(esc) = chars.next() else { return Err("a byte string escape".to_owned()) };
        match esc {
            'n' => out.push(b'\n'),
            'r' => out.push(b'\r'),
            't' => out.push(b'\t'),
            '0' => out.push(b'\0'),
            '\\' => out.push(b'\\'),
            '\'' => out.push(b'\''),
            '"' => out.push(b'"'),
            '\n' => {
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
            }
            'x' => out.push(hex_escape(&mut chars)?),
            'u' => return Err("unicode escape in byte string".to_owned()),
            other => return Err(format!("unknown byte escape: `{other}`")),
        }
    }
    Ok(out)
}

/// The byte a `\xNN` escape names, from exactly two hex digits and with no range
/// limit: a byte literal is the one literal kind where 0x80..=0xFF is the value
/// rather than an out-of-range escape.
fn hex_escape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<u8, String> {
    let mut digits = String::with_capacity(2);
    for _ in 0..2 {
        let Some(c) = chars.next() else { return Err("numeric character escape is too short".to_owned()) };
        if !c.is_ascii_hexdigit() {
            return Err(format!("invalid character in numeric character escape: `{c}`"));
        }
        digits.push(c);
    }
    Ok(u8::from_str_radix(&digits, 16).expect("two hex digits are one byte"))
}

fn raw_str_value(text: &str) -> Result<String, String> {
    let body = &text[1..]; // drop the `r`
    raw_string_inner(body)
}

fn raw_string_inner(body: &str) -> Result<String, String> {
    let hashes = body.bytes().take_while(|b| *b == b'#').count();
    let rest = &body[hashes..];
    let rest = rest.strip_prefix('"').ok_or("a raw string literal")?;
    let closing = format!("\"{}", "#".repeat(hashes));
    let end = rest.rfind(&closing).ok_or("a raw string literal")?;
    Ok(rest[..end].to_owned())
}

fn unescape_str(inner: &str) -> Result<String, String> {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(esc) = chars.next() else { return Err("a string escape".to_owned()) };
        match esc {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            '0' => out.push('\0'),
            '\\' => out.push('\\'),
            '\'' => out.push('\''),
            '"' => out.push('"'),
            '\n' => {
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
            }
            'x' => {
                let byte = hex_escape(&mut chars)?;
                // A `str` escape may only name an ASCII byte: `\xff` in a string
                // is rustc's "out of range hex escape", never `U+00FF`.
                if byte > 0x7f {
                    return Err("out of range hex escape".to_owned());
                }
                out.push(byte as char);
            }
            'u' => {
                if chars.next() != Some('{') {
                    return Err("a `\\u` escape".to_owned());
                }
                let mut hex = String::new();
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '}' {
                        closed = true;
                        break;
                    }
                    hex.push(c);
                }
                let code = u32::from_str_radix(&hex, 16)
                    .ok()
                    .filter(|_| closed)
                    .and_then(char::from_u32)
                    .ok_or_else(|| "invalid unicode character escape".to_owned())?;
                out.push(code);
            }
            other => return Err(format!("unknown character escape: `{other}`")),
        }
    }
    Ok(out)
}

fn inner_of(text: &str, prefix: usize) -> &str {
    if text.len() >= prefix + 1 {
        &text[prefix..text.len() - 1]
    } else {
        ""
    }
}

/// Re-parse macro argument tokens as a comma-separated expression list, standing
/// in for `syn`'s `Punctuated::<Expr, Comma>` over `mac.tokens`.
fn parse_expr_list(inner_src: &str, file: FileId, base: u32) -> Result<Vec<ExprTree>, String> {
    let lexed = lex::lex(inner_src, file, base).map_err(|e| e.message)?;
    let mut parser = Parser {
        src: lexed.src,
        tokens: lexed.tokens,
        pos: 0,
        file,
        expr_depth: 0,
        block_depth: 0,
        no_struct: false,
        stmt_pos: false,
        base: lexed.base,
        cfg: CfgSet::host(),
    };
    let mut exprs = Vec::new();
    while !parser.at_eof() {
        let e = parser.expr().map_err(|r| r.message)?;
        exprs.push(e);
        if !parser.eat_punct(",") {
            break;
        }
    }
    if !parser.at_eof() {
        return Err(format!("expected the end of the macro arguments at `{}`", parser.cur_text()));
    }
    Ok(exprs)
}


/// An `ExprTree` in the shapes [`ConstArgExpr`] carries — a literal, a path,
/// unary/binary arithmetic and casts over those — read back into the small
/// tree, mirroring `const_arg_expr` on the syn side. Anything wider is `None`
/// and the argument is refused where it is read.
fn const_arg_from_tree(expr: &ExprTree) -> Option<ConstArgExpr> {
    match &expr.kind {
        ExprKind::Int { value, .. } => Some(ConstArgExpr::Int(value.get())),
        ExprKind::Path(path) => Some(ConstArgExpr::Path(path.segments.clone())),
        ExprKind::Unary(op, inner) if matches!(op, UnOp::Neg | UnOp::Not) => {
            Some(ConstArgExpr::Unary(*op, Box::new(const_arg_from_tree(inner)?)))
        }
        ExprKind::Binary(op, left, right) => Some(ConstArgExpr::Binary(
            *op,
            Box::new(const_arg_from_tree(left)?),
            Box::new(const_arg_from_tree(right)?),
        )),
        ExprKind::Cast(cast) => Some(ConstArgExpr::Cast(
            Box::new(const_arg_from_tree(&cast.value)?),
            Box::new(cast.ty.clone()),
        )),
        ExprKind::Block(body) if body.stmts.is_empty() => body.tail.as_deref().and_then(const_arg_from_tree),
        _ => None,
    }
}

/// Whether a statement-position expression ends without a `;` because it is a
/// block expression: `if`, `match`, `while`, `loop`, `for`, a bare block, and an
/// `unsafe` block. Rust accepts these as statements with no semicolon, and
/// nothing else.
/// What a statement is once the `#[…]` run in front of it is judged: a lint level is
/// inert and drops, and any other attribute is refused by name on a binding or a macro
/// statement — the two shapes the `syn` front end judges (`syn::Stmt::Local` and
/// `syn::Stmt::Macro`). An attribute written on any other statement is dropped, which
/// is what that tree does with one, so this puts the refusal on the same statements
/// rather than on a wider set. A binding is refused before its pattern is read, which
/// is why `binding` decides it rather than the shape the pattern parser produced.
fn attribute_judged(refused: Option<&str>, form: StmtForm, binding: bool) -> StmtForm {
    let Some(what) = refused else { return form };
    if binding {
        return StmtForm::Unsupported(what.to_owned());
    }
    match &form {
        StmtForm::Expr(expr) if matches!(expr.kind, ExprKind::Macro(_)) => StmtForm::Unsupported(what.to_owned()),
        _ => form,
    }
}

fn ends_statement_bare(kind: &ExprKind) -> bool {
    match kind {
        ExprKind::If(_) | ExprKind::Match(_) | ExprKind::While(_) | ExprKind::Loop(_) | ExprKind::For(_) => true,
        ExprKind::Block(_) => true,
        ExprKind::Unsafe(inner) => matches!(inner.kind, ExprKind::Block(_)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_body, ExprKind, Refusal};
    use busty_span::FileId;

    fn refusal(src: &str) -> Option<Refusal> {
        parse_body(src, FileId(0), 0).err()
    }

    /// rustc's grammar puts `==` `!=` and `<` `>` `<=` `>=` at one precedence, so
    /// every order of two comparisons is a chain and a syntax error. Splitting the
    /// two groups made `a == b < c` parse as `a == (b < c)` — a program rustc
    /// refuses, compiled into one it would run if the operand types happened to
    /// fit.
    #[test]
    fn a_comparison_chain_is_refused_in_every_order() {
        for body in [
            "{ a == b < c }",
            "{ a < b == c }",
            "{ a == b == c }",
            "{ a < b < c }",
            "{ a != b >= c }",
        ] {
            let refused = refusal(body).unwrap_or_else(|| panic!("{body} must be refused"));
            assert_eq!(refused.message, "comparison operators cannot be chained", "{body}");
        }
    }

    /// The same operators parenthesised are one comparison each, which is how rustc
    /// reads them, so the refusal must not reach a written pair of groups.
    #[test]
    fn a_parenthesised_comparison_is_not_a_chain() {
        for body in [
            "{ (a == b) < c }",
            "{ a == (b < c) }",
            "{ x + 1 < 5 }",
            "{ 2 * 3 == 6 }",
        ] {
            assert!(refusal(body).is_none(), "{body} must parse");
        }
    }

    /// A statement's leading block-like expression ends at its closing brace, so
    /// the parenthesised expression after it is the block's tail — the shape ryu's
    /// `compute_pow5` and itoa's `div_rem_1e16` return a tuple through, which read
    /// as a call on the `if` and refused the whole body.
    #[test]
    fn a_block_like_statement_ends_at_its_brace() {
        for body in [
            "{ let a = v; if a > 3 { } (a, v) }",
            "{ if v < 10 { return (0, v); } (v / 10, v % 10) }",
            "{ match v { _ => 1 } (1, 2) }",
            "{ loop { break; } (1, 2) }",
            "{ while c { } (1, 2) }",
            "{ for i in 0..3 { } (1, 2) }",
            "{ unsafe { } (1, 2) }",
            "{ { } (1, 2) }",
        ] {
            let body_tree = parse_body(body, FileId(0), 0).unwrap_or_else(|e| panic!("{body} must parse: {}", e.message));
            let tail = body_tree.tail.as_ref().unwrap_or_else(|| panic!("{body} must have a tail"));
            assert!(matches!(&tail.kind, ExprKind::Tuple(_)), "{body}: the tail must be the tuple, not a call on the block-like");
        }
    }

    /// The statement boundary is a *statement* rule. A macro's argument list is a
    /// plain expression list, so a block-like there takes its operator: reading it
    /// as two values refused `println!("{}", unsafe { *p } + 1)` with "expected the
    /// end of the macro arguments at `+`", on a program rustc runs.
    #[test]
    fn a_macro_argument_keeps_the_operator_after_a_block_like() {
        for body in [
            "{ println!(\"{}\", unsafe { v } + 1) }",
            "{ println!(\"{} {}\", v, unsafe { v } * 2) }",
        ] {
            let body_tree = parse_body(body, FileId(0), 0).unwrap_or_else(|e| panic!("{body} must parse: {}", e.message));
            let tail = body_tree.tail.as_ref().unwrap_or_else(|| panic!("{body} must have a tail"));
            let ExprKind::Macro(invoked) = &tail.kind else { panic!("{body}: the tail must be the invocation: {tail:?}") };
            let last = invoked.args.last().unwrap_or_else(|| panic!("{body} must have an argument"));
            assert!(matches!(&last.kind, ExprKind::Binary(..)), "{body}: the argument must be one binary expression: {last:?}");
        }
    }

    /// The rule reads the *opening token* and looks one past the expression: a
    /// parenthesised value keeps its trailer, and a `.` or `?` after a block-like
    /// continues it (`unsafe { … }.method()` is one expression, which is how
    /// unicode-ident's `is_xid_start` returns its answer).
    #[test]
    fn a_parenthesised_primary_keeps_its_trailer() {
        for body in [
            "{ let a = 1; (a, a).0 }",
            "{ let f = h; (f)(1) }",
            "{ unsafe { v }.wrapping_add(1) & 1 != 0 }",
            "{ if c { 1 } else { 2 }.to_string() }",
        ] {
            let body_tree = parse_body(body, FileId(0), 0).unwrap_or_else(|e| panic!("{body} must parse: {}", e.message));
            let tail = body_tree.tail.as_ref().unwrap_or_else(|| panic!("{body} must have a tail"));
            assert!(
                !matches!(&tail.kind, ExprKind::If(_) | ExprKind::Unsafe(_)),
                "{body}: the trailer must attach: {tail:?}"
            );
        }
    }

    /// The first struct pattern a body's tail holds, so a test can read the
    /// binding a shorthand field made rather than the whole tree.
    fn struct_field(body: &str, field: &str) -> (bool, Option<bool>) {
        use crate::{MatchExpr, PatTree};
        let body_tree = parse_body(body, FileId(0), 0).unwrap_or_else(|e| panic!("{body} must parse: {}", e.message));
        let tail = body_tree.tail.as_ref().unwrap_or_else(|| panic!("{body} must have a tail"));
        let ExprKind::Match(matched) = &tail.kind else { panic!("{body}: the tail must be the match: {tail:?}") };
        let MatchExpr { arms, .. } = &**matched;
        for arm in arms {
            if let PatTree::Struct { fields, .. } = &arm.pattern {
                for (name, sub) in fields {
                    if name == field {
                        let PatTree::Binding { mutable, by_ref, .. } = sub else {
                            panic!("{body}: field `{field}` is not a binding: {sub:?}")
                        };
                        return (*mutable, *by_ref);
                    }
                }
            }
        }
        panic!("{body}: no struct pattern binds `{field}`");
    }

    /// A struct pattern's shorthand field writes its binding mode in front of the
    /// field's own name — `S { mut a }`, `S { ref a }`, `S { ref mut a }` — and
    /// the mode lands on the binding the shorthand makes, as the long form's does
    /// behind the colon. Before this the fast front end read the field name, then
    /// expected `:` or `,` and refused the whole body with
    /// ``expected `}`, found `a` `` on a shape `syn` parses and rustc accepts.
    #[test]
    fn a_shorthand_field_carries_its_binding_mode() {
        for (body, field, mutable, by_ref) in [
            ("{ match s { S { mut a } => a } }", "a", true, None),
            ("{ match s { S { ref a } => *a } }", "a", false, Some(false)),
            ("{ match s { S { ref mut a } => *a } }", "a", true, Some(true)),
            ("{ match s { S { a: mut b } => b } }", "a", true, None),
            ("{ match s { S { a: ref mut b } => *b } }", "a", true, Some(true)),
        ] {
            assert_eq!(struct_field(body, field), (mutable, by_ref), "{body}");
        }
    }

    /// `&&T` is one lexer token and two references. The tree the spelling names is
    /// `&(&T)`, and the `mut` that may follow the pair is the *inner* one's:
    /// rustc reads `&&mut T` as a shared reference over a mutable one. The
    /// differential test sees the same disagreement, but only where a corpus case
    /// spells one of these, so the shapes are pinned here.
    #[test]
    fn a_doubled_reference_annotation_is_two_references() {
        use crate::{IntTy, StmtForm, TySrc};

        let reference = |mutable: bool, of: TySrc| TySrc::Ref { mutable, of: Box::new(of) };
        let annotation = |body: &str| -> Result<TySrc, Refusal> {
            let tree = parse_body(body, FileId(0), 0)?;
            let stmt = tree.stmts.first().unwrap_or_else(|| panic!("{body}: no statement"));
            let StmtForm::Let(statement) = &stmt.form else {
                panic!("{body}: the first statement must be a let: {stmt:?}")
            };
            Ok(statement.ty.clone().expect("the let carries an annotation"))
        };
        let i32 = || TySrc::Int(IntTy::I32);
        let bytes = |mutable: bool| TySrc::Slice { mutable, bare: false, of: Box::new(TySrc::Int(IntTy::U8)) };

        for (body, want) in [
            ("{ let r: &&i32 = &xr; }", reference(false, reference(false, i32()))),
            ("{ let r: &&mut i32 = &mut xr; }", reference(false, reference(true, i32()))),
            ("{ let r: &mut &i32 = &mut xr; }", reference(true, reference(false, i32()))),
            ("{ let r: &&&i32 = &nn; }", reference(false, reference(false, reference(false, i32())))),
            ("{ let r: &&str = &s; }", reference(false, reference(false, TySrc::Str))),
            ("{ let r: &&[u8] = &xs; }", reference(false, bytes(false))),
            ("{ let r: &&mut [u8] = &mut xs; }", reference(false, bytes(true))),
        ] {
            match annotation(body) {
                Ok(got) => assert_eq!(got, want, "{body}"),
                Err(refusal) => panic!("{body} must parse: {}", refusal.message),
            }
        }
    }

    /// A macro invocation in type position: the `syn` front end carries the
    /// invocation as the spelling its `quote!` renders, and the expansion pass
    /// replaces it where the macro is in scope. All three positions a corpus
    /// case writes — a `let` annotation, a turbofish argument and a qualified
    /// path's self type — parse here with that same spelling.
    #[test]
    fn a_macro_invocation_in_type_position_parses() {
        use crate::{StmtForm, TySrc};

        let annotation = |body: &str| -> TySrc {
            let tree = parse_body(body, FileId(0), 0).unwrap_or_else(|r| panic!("{body}: {}", r.message));
            let stmt = tree.stmts.first().unwrap_or_else(|| panic!("{body}: no statement"));
            let StmtForm::Let(statement) = &stmt.form else {
                panic!("{body}: the first statement must be a let: {stmt:?}")
            };
            statement.ty.clone().expect("the let carries an annotation")
        };
        assert_eq!(annotation("{ let x: Ty![u] = 5; }"), TySrc::Unsupported("the type `Ty ! [u]`".to_owned()));

        assert!(parse_body("{ parse::<Ty![u8]>() }", FileId(0), 0).is_ok());
        let tree = parse_body("{ <Tok![,]>::default() }", FileId(0), 0).expect("a qualified path with a macro self type");
        let tail = tree.tail.as_ref().expect("a tail expression");
        let ExprKind::CallValue(call) = &tail.kind else {
            panic!("the tail must be the call on the qualified path: {tail:?}")
        };
        let ExprKind::QualifiedPath(qualified) = &call.callee.kind else {
            panic!("the callee must be a qualified path: {call:?}")
        };
        assert_eq!(qualified.self_ty, TySrc::Unsupported("the type `Tok ! [,]`".to_owned()));
    }

    /// The reverse: a shorthand field takes its mode and then its name and
    /// nothing else, so a token where the name should be is still refused, and a
    /// mode in front of a renamed field is refused by name rather than read as a
    /// prefix of the member — rustc answers `S { ref mut a: b }` with
    /// ``expected `,` `` and asks for the modifier after the colon.
    #[test]
    fn a_shorthand_field_refuses_what_follows_no_name() {
        for body in [
            "{ match s { S { mut } => 1 } }",
            "{ match s { S { mut a b } => a } }",
            "{ match s { S { ref mut a: b } => b } }",
            "{ match s { S { ref a: b } => b } }",
        ] {
            assert!(refusal(body).is_some(), "{body} must be refused");
        }
        assert_eq!(
            refusal("{ match s { S { ref mut a: b } => b } }").map(|r| r.message),
            Some("a binding mode in front of a struct pattern field that is renamed".to_owned()),
        );
    }
}
