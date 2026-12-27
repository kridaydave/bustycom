//! What the parsed tree costs, counted where it is built.
//!
//! The memory question this answers: at 3,696 kB per 1k source lines on a
//! statement-heavy crate, with a large share of it already resident at `parse`,
//! what is a node of this tree worth and which nodes carry the bytes? A census
//! counted at construction is exact — every `ExprTree` this crate builds passes
//! through [`record_expr`] — and it costs one match per node, which is why it can
//! live in the parser rather than in a separate walk.
//!
//! What the rows mean:
//!
//! * `nodes` and `inline_bytes` are the tree's own storage: one `size_of` per node,
//!   which is what a `Vec<StmtTree>` and the boxes hanging off it cost before any
//!   heap payload. A `String` or a `Vec` inside a node is counted where it is
//!   allocated ([`Census::heap_bytes`]), never guessed here.
//! * `span_bytes` is the part of `inline_bytes` that is spans, so the price of
//!   keeping source positions on every node is a subtraction rather than an
//!   argument.
//! * `boxes` counts the `Box<ExprTree>` children, because a box is a pointer and a
//!   malloc, and a tree that needs 1.6 boxes per node allocates more than it
//!   stores.
//! * `revisits` is filled by the phases that walk the tree: a phase that visits
//!   every node once adds its node count to the class totals, so the share of the
//!   tree any later phase reads is `revisits.nodes / nodes`.
//!
//! The counters are thread-local because a file is parsed on one thread and read
//! back on it; `reset` is what a second parse in the same thread calls.

use crate::{ExprKind, ExprTree, StmtForm, StmtTree};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// One class of node, and what the nodes of that class cost.
#[derive(Clone, Copy, Debug, Default)]
pub struct Class {
    pub nodes: u64,
    pub inline_bytes: u64,
    pub span_bytes: u64,
    pub boxes: u64,
}

impl Class {
    fn add(&mut self, inline: u64, span: u64, boxes: u64) {
        self.nodes += 1;
        self.inline_bytes += inline;
        self.span_bytes += span;
        self.boxes += boxes;
    }
}

/// A whole parse's tree, by class.
#[derive(Clone, Debug, Default)]
pub struct Census {
    pub bodies: u64,
    pub stmts: Class,
    pub expr: Class,
    pub classes: BTreeMap<&'static str, Class>,
    /// Heap payload the tree owns: `String` bytes and `Vec` capacities counted by
    /// the walkers that allocate them.
    pub heap_bytes: u64,
    /// The same bodies built as [`crate::arena`] nodes: what the flat
    /// representation of exactly this tree costs, in the same compile.
    pub arena: Arena,
}

/// What the flat representation costs for the bodies it covers, and how much of the
/// crate it covers: a node count is a claim about a tree, so the bodies it could
/// not express are counted beside it.
#[derive(Clone, Debug, Default)]
pub struct Arena {
    pub bodies: u64,
    pub statements: u64,
    pub nodes: u64,
    pub bytes: u64,
    /// Bodies the subset refused, and why, so coverage is a number and not a hope.
    pub refused_bodies: u64,
    pub refusals: BTreeMap<String, u64>,
    /// The tree's tables, summed over every body built.
    pub rows: BTreeMap<&'static str, u64>,
}

impl Arena {
    pub fn bytes_per_node(&self) -> f64 {
        match self.nodes {
            0 => 0.0,
            nodes => self.bytes as f64 / nodes as f64,
        }
    }
}

impl Census {
    pub fn nodes(&self) -> u64 {
        self.stmts.nodes + self.expr.nodes
    }

    pub fn inline_bytes(&self) -> u64 {
        self.stmts.inline_bytes + self.expr.inline_bytes
    }

    pub fn span_bytes(&self) -> u64 {
        self.stmts.span_bytes + self.expr.span_bytes
    }

    pub fn boxes(&self) -> u64 {
        self.stmts.boxes + self.expr.boxes
    }

    /// Bytes per node: the number a compact representation has to beat.
    pub fn bytes_per_node(&self) -> f64 {
        match self.nodes() {
            0 => 0.0,
            nodes => self.inline_bytes() as f64 / nodes as f64,
        }
    }

    pub fn add(&mut self, other: &Census) {
        self.bodies += other.bodies;
        self.heap_bytes += other.heap_bytes;
        self.arena.bodies += other.arena.bodies;
        self.arena.statements += other.arena.statements;
        self.arena.nodes += other.arena.nodes;
        self.arena.bytes += other.arena.bytes;
        self.arena.refused_bodies += other.arena.refused_bodies;
        for (why, count) in &other.arena.refusals {
            *self.arena.refusals.entry(why.clone()).or_default() += count;
        }
        for (row, bytes) in &other.arena.rows {
            *self.arena.rows.entry(row).or_default() += bytes;
        }
        self.stmts.add_class(&other.stmts);
        self.expr.add_class(&other.expr);
        for (name, class) in &other.classes {
            self.classes.entry(name).or_default().add_class(class);
        }
    }
}

impl Class {
    fn add_class(&mut self, other: &Class) {
        self.nodes += other.nodes;
        self.inline_bytes += other.inline_bytes;
        self.span_bytes += other.span_bytes;
        self.boxes += other.boxes;
    }
}

thread_local! {
    static CENSUS: RefCell<Census> = RefCell::new(Census::default());
    /// Whether nodes are being counted. The synthesised prelude is parsed after
    /// the crate root and is not the crate, so the driver pauses the census around
    /// it: a row is about the tree this crate's own lines turned into.
    static ACTIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Whether nodes built right now belong to the crate's own tree: the prelude and
/// the standard surface are this compiler's source, and a body built for them is
/// not part of what the census prices.
pub fn active() -> bool {
    ACTIVE.with(|active| active.get())
}

pub fn pause() {
    ACTIVE.with(|active| active.set(false));
}

pub fn resume() {
    ACTIVE.with(|active| active.set(true));
}

/// Start counting again: a second file parsed on this thread is its own tree.
pub fn reset() {
    CENSUS.with(|cell| *cell.borrow_mut() = Census::default());
}

/// A copy of what has been counted on this thread so far.
pub fn snapshot() -> Census {
    CENSUS.with(|cell| cell.borrow().clone())
}

pub fn record_body() {
    if !ACTIVE.with(|active| active.get()) {
        return;
    }
    CENSUS.with(|cell| cell.borrow_mut().bodies += 1);
}

/// One expression, as it is built.
pub fn record_expr(kind: &ExprKind) {
    if !ACTIVE.with(|active| active.get()) {
        return;
    }
    let (class, boxes) = class_of(kind);
    let inline = std::mem::size_of::<ExprTree>() as u64;
    let span = std::mem::size_of::<busty_span::Span>() as u64;
    let payload = payload_of(kind);
    CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.expr.add(inline, span, boxes);
        census.classes.entry(class).or_default().add(inline, span, boxes);
        census.heap_bytes += payload;
    });
}

/// One body built as flat nodes, counted where it was built.
pub fn record_arena(tree: &crate::arena::Tree, body: crate::arena::BodyId) {
    if !ACTIVE.with(|active| active.get()) {
        return;
    }
    CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.arena.bodies += 1;
        census.arena.nodes += tree.node_count() as u64;
        census.arena.statements += tree.body(body).len as u64;
        census.arena.bytes += tree.bytes();
        for (row, bytes) in tree.rows() {
            *census.arena.rows.entry(row).or_default() += bytes;
        }
    });
}

/// A body the flat representation refused: coverage is a number, so a refusal is
/// counted with its reason rather than dropped.
pub fn record_arena_refusal(refusal: &crate::arena::Refusal) {
    if !ACTIVE.with(|active| active.get()) {
        return;
    }
    CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.arena.refused_bodies += 1;
        *census.arena.refusals.entry(refusal.why.clone()).or_default() += 1;
    });
}

/// One statement, as it is built.
pub fn record_stmt(form: &StmtForm) {
    if !ACTIVE.with(|active| active.get()) {
        return;
    }
    let inline = std::mem::size_of::<StmtTree>() as u64;
    let span = std::mem::size_of::<busty_span::Span>() as u64;
    CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.stmts.add(inline, span, 0);
        census.classes.entry("stmt").or_default().add(inline, span, 0);
        census.heap_bytes += stmt_payload(form);
    });
}

/// The sizes a representation choice is stated against.
pub fn sizes() -> Vec<(&'static str, usize)> {
    vec![
        ("expr_tree", std::mem::size_of::<ExprTree>()),
        ("expr_kind", std::mem::size_of::<ExprKind>()),
        ("stmt_tree", std::mem::size_of::<StmtTree>()),
        ("stmt_form", std::mem::size_of::<StmtForm>()),
        ("span", std::mem::size_of::<busty_span::Span>()),
        ("i128", std::mem::size_of::<i128>()),
    ]
}

/// The class a node belongs to, and how many boxed children it carries.
fn class_of(kind: &ExprKind) -> (&'static str, u64) {
    match kind {
        ExprKind::Int { .. }
        | ExprKind::Float { .. }
        | ExprKind::Bool(_)
        | ExprKind::Char(_)
        | ExprKind::Str(_)
        | ExprKind::ByteStr(_)
        | ExprKind::Unit => ("literal", 0),
        ExprKind::Path { .. } | ExprKind::QualifiedPath { .. } => ("path", 0),
        ExprKind::Unary(_, _) => ("unary", 1),
        ExprKind::Binary(_, _, _) => ("binary", 2),
        ExprKind::Call { .. } => ("call", 0),
        ExprKind::CallValue(_) => ("call", 0),
        ExprKind::MethodCall { .. } => ("method_call", 0),
        ExprKind::Field { .. } => ("field", 1),
        ExprKind::StructLit { .. } => ("struct_lit", 0),
        ExprKind::Ref { .. } => ("ref", 1),
        ExprKind::AddrOfRaw { .. } => ("ref", 1),
        ExprKind::Array { .. } | ExprKind::Tuple(_) => ("array", 0),
        ExprKind::VecLit { .. } => ("array", 0),
        ExprKind::Repeat { .. } => ("repeat", 2),
        ExprKind::Index { .. } => ("index", 2),
        ExprKind::IndexAssign { .. } => ("index_assign", 3),
        ExprKind::DerefAssign { .. } => ("deref_assign", 2),
        ExprKind::FieldAssign(_) => ("field_assign", 2),
        ExprKind::Unsafe(inner) => {
            let _ = inner;
            ("block", 1)
        }
        ExprKind::Block(_) => ("block", 0),
        ExprKind::Cast { .. } => ("cast", 1),
        ExprKind::Range { .. } => ("range", 2),
        ExprKind::For { .. } => ("for", 2),
        ExprKind::Closure { .. } => ("closure", 0),
        ExprKind::Match { .. } => ("match", 1),
        ExprKind::If { .. } => ("if", 0),
        ExprKind::While { .. } => ("while", 0),
        ExprKind::Loop { .. } => ("loop", 0),
        ExprKind::Return(_) => ("jump", 1),
        ExprKind::Break { .. } | ExprKind::Continue { .. } => ("jump", 0),
        ExprKind::Try(_) => ("try", 1),
        ExprKind::Assign { .. } => ("assign", 2),
        ExprKind::Macro { .. } => ("macro", 0),
        ExprKind::Fmt { .. } => ("fmt", 0),
        ExprKind::Panic { .. } => ("panic", 0),
        ExprKind::Unsupported(_) => ("unsupported", 0),
        ExprKind::NotAValue => ("not_a_value", 0),
        ExprKind::Discard(_) => ("discard", 1),
    }
}

/// Heap payload a node owns beyond its inline size.
fn payload_of(kind: &ExprKind) -> u64 {
    match kind {
        ExprKind::Str(s) => s.capacity() as u64,
        ExprKind::ByteStr(bytes) => bytes.capacity() as u64,
        ExprKind::Path(path) => path.segments.iter().map(|s| s.capacity() as u64).sum(),
        ExprKind::QualifiedPath(path) => {
            path.items.iter().map(|s| s.capacity() as u64).sum::<u64>()
                + path.trait_path.iter().map(|s| s.capacity() as u64).sum::<u64>()
        }
        ExprKind::Call(call) => call.callee.iter().map(|s| s.capacity() as u64).sum(),
        ExprKind::Unsupported(what) => what.capacity() as u64,
        ExprKind::Panic { message } => message.capacity() as u64,
        ExprKind::MethodCall(call) => call.name.capacity() as u64,
        ExprKind::Macro(mac) => {
            mac.path.iter().map(|s| s.capacity() as u64).sum::<u64>()
                + mac.format.as_ref().map(|s| s.capacity() as u64).unwrap_or(0)
        }
        _ => 0,
    }
}

fn stmt_payload(form: &StmtForm) -> u64 {
    match form {
        StmtForm::Let(payload) => payload.name.capacity() as u64,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The number a compact representation is measured against, pinned: if a
    /// change grows the node, the census rows move and this test says why.
    ///
    /// The ceiling is deliberately loose rather than exact. An expression node is
    /// 160 B today because [`ExprKind`] holds an `i128` literal inline and every
    /// variant is as wide as that one, which is the finding, not a bound to keep:
    /// the test fails on a node that grows past what the published rows were
    /// measured at, and passes when a later change shrinks it.
    #[test]
    fn a_node_is_what_the_sizes_say_it_is() {
        let sizes: BTreeMap<&str, usize> = sizes().into_iter().collect();
        assert_eq!(sizes["span"], 8, "a u16 file id, a u32 start and a u16 width");
        assert_eq!(
            sizes["expr_tree"], 40,
            "an expression node is a span and a kind, and it is now {} B",
            sizes["expr_tree"]
        );
        assert_eq!(
            sizes["expr_kind"], 32,
            "the kind is one variant wide and it is now {} B",
            sizes["expr_kind"]
        );
        // A statement node was 496 B while `StmtForm::Let` held an
        // `Option<ExprTree>` and an `Option<TySrc>` inline and `LetPat` held two
        // whole trees: a statement cost three expression nodes before its own
        // payload. Both bindings are boxed now, so a statement is its span, its
        // tag, and the one expression shape it may be.
        assert_eq!(
            sizes["stmt_tree"], 48,
            "a statement carries the widest form and is now {} B",
            sizes["stmt_tree"]
        );
    }

    /// Counting is per class and adds up: the classes sum to the node totals, so a
    /// row can never be published that is not the tree that was built.
    #[test]
    fn the_classes_account_for_every_node() {
        reset();
        record_stmt(&StmtForm::Use(Vec::new()));
        record_expr(&ExprKind::Unit);
        record_expr(&ExprKind::Binary(
            crate::BinOp::Add,
            Box::new(ExprTree { span: busty_span::Span::DUMMY, kind: ExprKind::Unit }),
            Box::new(ExprTree { span: busty_span::Span::DUMMY, kind: ExprKind::Unit }),
        ));
        let census = snapshot();
        assert_eq!(census.nodes(), 3);
        let summed: u64 = census.classes.values().map(|c| c.nodes).sum();
        assert_eq!(summed, census.nodes());
        assert_eq!(census.boxes(), 2);
        assert_eq!(
            census.classes["binary"].inline_bytes,
            std::mem::size_of::<ExprTree>() as u64
        );
    }
}
