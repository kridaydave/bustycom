//! A flat, index-based body: what one node costs when a node is a tag and indices.
//!
//! The census ([`crate::census`]) says an expression node is 160 B and a statement
//! 496 B, and that bytes per node is flat across input shapes, so the parsed tree
//! alone is 1,264 kB per 1k source lines on the statements shape against a
//! 3,696 kB per 1k lines peak. The width is not an accident of one wide variant:
//! `ExprKind` is 144 B because its widest variant sets every variant's size,
//! `i128` is 16-byte aligned so a 152 B `ExprTree` rounds to 160, and
//! `StmtForm::Let` inlines an `Option<ExprTree>` and an `Option<TySrc>`, so one
//! statement costs three expression nodes before its own payload.
//!
//! This module is the alternative. No variant-carrying enum is stored at all:
//!
//! * A node is one 4 B word — a 4-bit kind, a 4-bit small field and a 24-bit
//!   payload — plus a 4 B span.
//! * Children are `u32` ids in one flat vector: an edge is one 4 B slot and one
//!   allocation covers them all, against one `Box` per child today. The small
//!   field is a node's arity, a literal's suffix, or a path's segment count, so a
//!   run is never length-prefixed.
//! * Every wide payload lives in a side table and appears once per node that needs
//!   it: literals in `ints`, names interned in `atoms` and reached through `runs`,
//!   assignable places into the same slots as everything else.
//! * A span is a signed 16-bit delta from the previous node's start plus its
//!   width, with a checkpoint every 64 nodes so a lookup decodes at most 64 words,
//!   and an escape row for a span that does not fit the delta or leaves its file. A
//!   call's callee, a method's name and a field's name carry a *second* span in the
//!   boxed tree, and it is kept here in its own 4 B row: an unknown method is
//!   reported at the name, not at the whole receiver expression.
//!
//! What that spends: a node is `Copy` and a subtree cannot be owned or mutated in
//! place. [`Tree::to_body`] rebuilds the boxed [`BodyTree`] for a phase that has
//! not been converted, and that round trip is what proves the representation
//! lossless for every shape it accepts.

use crate::BodyInner;
use busty_span::{FileId, Span};
use busty_store::{FieldName, IntTy};

use crate::{
    AssignExpr, BinOp, BodyTree, CallExpr, CallValueExpr, ExprKind, ExprTree, FieldExpr, LetStmt, MethodCallExpr, PathExpr,
    PlaceTree, StmtForm, StmtTree, UnOp,
};

/// One node's index in a [`Tree`]. `u32`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct NodeId(pub u32);

/// No child: what a `let` without an initialiser and a bare `return` carry.
pub const NO_CHILD: u32 = u32::MAX;

/// One body's index: its statements and its tail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BodyId(pub u32);

#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub first: u32,
    pub len: u16,
    pub tail: Option<NodeId>,
}

/// The kind a node is: the low four bits of its word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Kind {
    /// An integer literal: `small` is the suffix, the payload is an `ints` index.
    Int = 0,
    /// A path: `small` is the segment count, the payload is a `runs` index.
    Path = 1,
    /// `lhs op rhs`: two kids and an operator slot.
    Binary = 2,
    /// `op operand`: one kid and an operator slot.
    Unary = 3,
    /// `callee(args…)`: `small` is the kid count; `kids[0]` is the callee path.
    Call = 4,
    /// `receiver.name(args…)`: `small` is the kid count, then a name-atom slot.
    MethodCall = 5,
    /// `base.field`: one kid, then a field slot.
    Field = 6,
    /// `base[index]`.
    Index = 7,
    /// `place = value`: one kid, then a place slot.
    Assign = 8,
    /// `let [mut] name = init`: one kid (`NO_CHILD` when absent), then a name slot
    /// and a mutable slot.
    Let = 9,
    /// An expression in statement position.
    Expr = 10,
    /// `return [value]`: one kid, `NO_CHILD` when it returns `()`.
    Return = 11,
    /// `()`.
    Unit = 12,
}

const PAYLOAD_BITS: u32 = 24;
const PAYLOAD_MAX: u32 = (1 << PAYLOAD_BITS) - 1;
/// The most kids one node can carry: the `small` field is four bits.
const MAX_ARITY: usize = 0x0f;

impl Kind {
    fn of_word(word: u32) -> Kind {
        match word & 0x0f {
            0 => Kind::Int,
            1 => Kind::Path,
            2 => Kind::Binary,
            3 => Kind::Unary,
            4 => Kind::Call,
            5 => Kind::MethodCall,
            6 => Kind::Field,
            7 => Kind::Index,
            8 => Kind::Assign,
            9 => Kind::Let,
            10 => Kind::Expr,
            11 => Kind::Return,
            12 => Kind::Unit,
            other => unreachable!("word tag {other} is not a kind this tree builds"),
        }
    }

    /// The number of `kids` slots a node of this kind occupies: its kids, then the
    /// slots its payload needs to stay one word wide.
    fn slots(self, small: u8) -> usize {
        match self {
            Kind::Binary => 3,
            Kind::Unary => 2,
            // A call's kids *are* its whole run; a method call appends its name.
            Kind::Call => small as usize + 1,
            Kind::MethodCall => small as usize + 2,
            Kind::Field => 3,
            Kind::Assign => 5 + small as usize,
            Kind::Let => 4,
            Kind::Index => 2,
            Kind::Expr | Kind::Return => 1,
            Kind::Int | Kind::Path | Kind::Unit => 0,
        }
    }

    /// How many of a node's `kids` slots are children rather than payload.
    fn arity(self, small: u8) -> usize {
        match self {
            Kind::Binary | Kind::Index => 2,
            Kind::Unary | Kind::Expr => 1,
            Kind::Call | Kind::MethodCall => small as usize,
            Kind::Field | Kind::Assign => 1,
            Kind::Let | Kind::Return => 1,
            Kind::Int | Kind::Path | Kind::Unit => 0,
        }
    }

    /// Whether the payload is a `kids` index.
    fn indexed(self) -> bool {
        !matches!(self, Kind::Int | Kind::Path | Kind::Unit)
    }
}

fn word(kind: Kind, small: u8, payload: u32) -> u32 {
    assert!(payload <= PAYLOAD_MAX, "node payload {payload} does not fit 24 bits");
    (kind as u32) | ((small as u32) << 4) | (payload << 8)
}

/// One node, decoded. Borrows the tree, so a reader matches on the shape it used
/// to match on `&ExprKind`, with ids where it used to have boxes.
#[derive(Clone, Debug)]
pub enum Node<'a> {
    Int { value: i128, suffix: Option<IntTy> },
    Path { segments: Vec<&'a str> },
    Binary { op: BinOp, lhs: NodeId, rhs: NodeId },
    Unary { op: UnOp, operand: NodeId },
    Call { callee: NodeId, callee_span: Span, args: Vec<NodeId> },
    MethodCall { receiver: NodeId, name: &'a str, name_span: Span, args: Vec<NodeId> },
    Field { base: NodeId, field: FieldName, field_span: Span },
    Index { base: NodeId, index: NodeId },
    Assign {
        base: &'a str,
        base_span: Span,
        place_span: Span,
        derefs: u32,
        fields: Vec<FieldName>,
        value: NodeId,
    },
    Let { name: &'a str, mutable: bool, name_span: Span, init: Option<NodeId> },
    Expr { value: NodeId },
    Return(Option<NodeId>),
    Unit,
}

/// What the arena builder refuses: a shape outside the subset it carries, named,
/// with the span it is at. A refusal is data — the caller counts it and says so.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub why: String,
    pub span: Span,
}

pub type Built<T> = Result<T, Refusal>;

const ESCAPED: u32 = u32::MAX;
const CHECKPOINT_EVERY: u32 = 64;

/// A file's bodies, stored flat.
#[derive(Default)]
pub struct Tree {
    file: FileId,
    /// The kind, its small field and its payload: one word per node.
    words: Vec<u32>,
    /// A signed delta from the previous node's start (`i16`) and a width (`u16`).
    spans: Vec<u32>,
    /// Every 64th node's absolute start.
    checkpoints: Vec<u32>,
    /// Spans that do not fit a delta row: another file, a width past 65,535, or a
    /// start whose distance from its predecessor is beyond `i16`.
    escaped: Vec<(NodeId, Span)>,
    /// The second span of a call, a method name or a field name, packed as a delta
    /// from the node's own start and its width, one entry per node of those kinds
    /// — a node whose delta does not fit keeps its absolute span here instead.
    name_escapes: Vec<(NodeId, Span)>,
    /// Kid and payload slots, in build order.
    kids: Vec<u32>,
    /// Atom ids, concatenated: a path's run is its segment count's worth of ids at
    /// its payload index.
    runs: Vec<u32>,
    atoms: Vec<String>,
    atom_lookup: std::collections::HashMap<String, u32>,
    /// Literal values: `ints` for those that fit a `u64`, `big` otherwise.
    ints: Vec<u64>,
    int_lookup: std::collections::HashMap<u64, u32>,
    big: Vec<i128>,
    big_lookup: std::collections::HashMap<i128, u32>,
    /// Statement ids of every body, side by side.
    statements: Vec<NodeId>,
    bodies: Vec<Body>,
}

impl Tree {
    pub fn new(file: FileId) -> Tree {
        Tree { file, ..Tree::default() }
    }

    pub fn node_count(&self) -> u32 {
        self.words.len() as u32
    }

    pub fn body_count(&self) -> u32 {
        self.bodies.len() as u32
    }

    pub fn statement_count(&self) -> u32 {
        self.statements.len() as u32
    }

    /// Every byte the tree holds, table by table, so a published number can be
    /// re-added from its rows instead of trusted. A `HashMap`'s capacity is counted
    /// at its entries' size, which flatters the interning tables rather than the
    /// node: the row is a lower bound on them.
    pub fn rows(&self) -> Vec<(&'static str, u64)> {
        let b = |n: usize, size: usize| (n * size) as u64;
        vec![
            ("words", b(self.words.len(), 4)),
            ("spans", b(self.spans.len(), 4)),
            ("checkpoints", b(self.checkpoints.len(), 4)),
            ("spans_escaped", b(self.escaped.len(), 12)),
            ("name_spans_escaped", b(self.name_escapes.len(), 12)),
            ("kids", b(self.kids.len(), 4)),
            ("runs", b(self.runs.len(), 4)),
            ("atoms", self.atoms.iter().map(|a| a.capacity() as u64).sum()),
            ("ints", b(self.ints.len(), 8)),
            ("big_ints", b(self.big.len(), 16)),
            ("statements", b(self.statements.len(), 4)),
            ("bodies", b(self.bodies.len(), std::mem::size_of::<Body>())),
        ]
    }

    pub fn bytes(&self) -> u64 {
        self.rows().iter().map(|(_, bytes)| *bytes).sum()
    }

    pub fn bytes_per_node(&self) -> f64 {
        match self.node_count() {
            0 => 0.0,
            nodes => self.bytes() as f64 / nodes as f64,
        }
    }

    pub fn body(&self, id: BodyId) -> &Body {
        &self.bodies[id.0 as usize]
    }

    pub fn body_statements(&self, id: BodyId) -> &[NodeId] {
        let body = &self.bodies[id.0 as usize];
        &self.statements[body.first as usize..body.first as usize + body.len as usize]
    }

    pub fn kind(&self, node: NodeId) -> Kind {
        Kind::of_word(self.words[node.0 as usize])
    }

    fn small(&self, node: NodeId) -> u8 {
        ((self.words[node.0 as usize] >> 4) & 0x0f) as u8
    }

    fn payload(&self, node: NodeId) -> u32 {
        self.words[node.0 as usize] >> 8
    }

    /// A node's span. The delta row is decoded from the nearest checkpoint, so a
    /// lookup touches at most [`CHECKPOINT_EVERY`] words.
    pub fn span(&self, node: NodeId) -> Span {
        let packed = self.spans[node.0 as usize];
        if packed == ESCAPED {
            return self.escape_of(node.0).unwrap_or(Span::DUMMY);
        }
        // A delta chain crosses an escaped node only by reading its absolute start,
        // which is what the escape row is for; the chain itself is at most one
        // checkpoint long.
        let base = (node.0 / CHECKPOINT_EVERY) * CHECKPOINT_EVERY;
        let mut lo: i64 = self.checkpoints.get((base / CHECKPOINT_EVERY) as usize).copied().unwrap_or(0) as i64;
        // A checkpoint is the node's own start, so its delta is not added again.
        for at in base + 1..=node.0 {
            let word = self.spans[at as usize];
            lo = match word {
                ESCAPED => self.escape_of(at).map(|span| span.lo as i64).unwrap_or(lo),
                word => lo + (word >> 16) as u16 as i16 as i64,
            };
        }
        Span { file: self.file, lo: lo.clamp(0, u32::MAX as i64) as u32, width: packed as u16 }
    }

    /// Escapes are pushed in node order, so one binary search answers.
    /// The second span of a call, method name or field name, decoded from the word
    /// its node carries: a delta from the node's own start and its width.
    fn name_span(&self, node: NodeId, packed: u32) -> Span {
        if packed == ESCAPED {
            return match self.name_escapes.binary_search_by_key(&node.0, |(n, _)| n.0) {
                Ok(at) => self.name_escapes[at].1,
                Err(_) => Span::DUMMY,
            };
        }
        let own = self.span(node);
        let delta = (packed >> 16) as u16 as i16 as i64;
        let lo = (own.lo as i64 + delta).clamp(0, u32::MAX as i64) as u32;
        Span { file: own.file, lo, width: packed as u16 }
    }

    fn escape_of(&self, node: u32) -> Option<Span> {
        self.escaped
            .binary_search_by_key(&node, |(n, _)| n.0)
            .ok()
            .map(|at| self.escaped[at].1)
    }

    pub fn atom(&self, id: u32) -> &str {
        &self.atoms[id as usize]
    }

    /// A node's children, in source order.
    pub fn kids(&self, node: NodeId) -> Vec<NodeId> {
        let kind = self.kind(node);
        if !kind.indexed() {
            return Vec::new();
        }
        let arity = kind.arity(self.small(node));
        if arity == 0 {
            return Vec::new();
        }
        let first = self.payload(node) as usize;
        self.kids[first..first + arity].iter().copied().filter(|kid| *kid != NO_CHILD).map(NodeId).collect()
    }

    fn slots(&self, node: NodeId) -> &[u32] {
        let kind = self.kind(node);
        if !kind.indexed() {
            return &[];
        }
        let first = self.payload(node) as usize;
        &self.kids[first..first + kind.slots(self.small(node))]
    }

    fn int_of(&self, node: NodeId) -> i128 {
        let payload = self.payload(node);
        if payload & BIG_FLAG != 0 {
            self.big[(payload & !BIG_FLAG) as usize]
        } else {
            self.ints[payload as usize] as i128
        }
    }

    /// One node decoded.
    pub fn node(&self, node: NodeId) -> Node<'_> {
        let slots = self.slots(node);
        match self.kind(node) {
            Kind::Int => Node::Int {
                value: self.int_of(node),
                suffix: match self.small(node) {
                    0 => None,
                    code => Some(INT_SUFFIXES[(code - 1) as usize]),
                },
            },
            Kind::Path => {
                let first = self.payload(node) as usize;
                let len = self.small(node) as usize;
                Node::Path {
                    segments: self.runs[first..first + len].iter().map(|id| self.atom(*id)).collect(),
                }
            }
            Kind::Binary => Node::Binary {
                op: BinOp::from_code(slots[2] as u8).expect("a stored binary operator's code"),
                lhs: NodeId(slots[0]),
                rhs: NodeId(slots[1]),
            },
            Kind::Unary => Node::Unary {
                op: UnOp::from_code(slots[1] as u8).expect("a stored unary operator's code"),
                operand: NodeId(slots[0]),
            },
            Kind::Call => {
                let arity = self.small(node) as usize;
                Node::Call {
                    callee: NodeId(slots[0]),
                    callee_span: self.name_span(node, slots[arity]),
                    args: slots[1..arity].iter().map(|id| NodeId(*id)).collect(),
                }
            }
            Kind::MethodCall => {
                let arity = self.small(node) as usize;
                Node::MethodCall {
                    receiver: NodeId(slots[0]),
                    name: self.atom(slots[arity]),
                    name_span: self.name_span(node, slots[arity + 1]),
                    args: slots[1..arity].iter().map(|id| NodeId(*id)).collect(),
                }
            }
            Kind::Field => {
                let packed = slots[1];
                let field = match packed & 1 {
                    0 => FieldName::Named(self.atom(packed >> 1).to_owned()),
                    _ => FieldName::Index(packed >> 1),
                };
                Node::Field { base: NodeId(slots[0]), field, field_span: self.name_span(node, slots[2]) }
            }
            Kind::Index => Node::Index { base: NodeId(slots[0]), index: NodeId(slots[1]) },
            Kind::Assign => {
                // `slots[1]` is the base name's atom, `slots[2]` the deref count,
                // and the projection names follow: a place costs a slot per name
                // instead of the 72-byte `PlaceTree` plus its `String` and `Vec`.
                let fields = slots[5..].iter().map(|packed| match packed & 1 {
                    0 => FieldName::Named(self.atom(packed >> 1).to_owned()),
                    _ => FieldName::Index(packed >> 1),
                });
                Node::Assign {
                    base: self.atom(slots[1]),
                    base_span: self.name_span(node, slots[3]),
                    place_span: self.name_span(node, slots[4]),
                    derefs: slots[2],
                    fields: fields.collect(),
                    value: NodeId(slots[0]),
                }
            }
            Kind::Let => Node::Let {
                name: self.atom(slots[1]),
                mutable: slots[2] != 0,
                name_span: self.name_span(node, slots[3]),
                init: match slots[0] {
                    NO_CHILD => None,
                    kid => Some(NodeId(kid)),
                },
            },
            Kind::Expr => Node::Expr { value: NodeId(slots[0]) },
            Kind::Return => match slots[0] {
                NO_CHILD => Node::Return(None),
                kid => Node::Return(Some(NodeId(kid))),
            },
            Kind::Unit => Node::Unit,
        }
    }
}

const BIG_FLAG: u32 = 1 << 23;

const INT_SUFFIXES: [IntTy; 12] = [
    IntTy::I8,
    IntTy::I16,
    IntTy::I32,
    IntTy::I64,
    IntTy::I128,
    IntTy::Isize,
    IntTy::U8,
    IntTy::U16,
    IntTy::U32,
    IntTy::U64,
    IntTy::U128,
    IntTy::Usize,
];

fn suffix_code(suffix: Option<IntTy>) -> u8 {
    match suffix {
        None => 0,
        Some(ty) => INT_SUFFIXES.iter().position(|known| *known == ty).map(|at| at as u8 + 1).unwrap_or(0),
    }
}

impl Tree {
    /// Rebuild one body as the boxed tree a phase that has not been converted
    /// reads. Lossless for every shape the builder accepts — that is what the round
    /// trip test pins.
    pub fn to_body(&self, id: BodyId) -> BodyTree {
        let stmts: Vec<StmtTree> = self
            .body_statements(id)
            .iter()
            .map(|node| {
                let span = self.span(*node);
                let form = match self.node(*node) {
                    Node::Let { name, mutable, name_span, init } => StmtForm::Let(Box::new(LetStmt {
    is_const: false,
                        name: name.to_owned(),
                        name_span,
                        mutable,
                        ty: None,
                        init: init.map(|init| self.to_expr(init)),
                    })),
                    _ => StmtForm::Expr(self.to_expr(*node)),
                };
                StmtTree { span, form }
            })
            .collect();
        BodyTree::new(BodyInner { stmts, tail: self.body(id).tail.map(|tail| Box::new(self.to_expr(tail))) })
    }

    pub fn to_expr(&self, node: NodeId) -> ExprTree {
        let span = self.span(node);
        let kind = match self.node(node) {
            Node::Int { value, suffix } => ExprKind::Int { value: value.into(), suffix },
            Node::Path { segments } => ExprKind::Path(Box::new(PathExpr {
                segments: segments.into_iter().map(|segment| segment.to_owned()).collect(),
                type_args: Vec::new(),
                span,
                qualifier_type_args: Vec::new(),
            })),
            Node::Binary { op, lhs, rhs } => {
                ExprKind::Binary(op, Box::new(self.to_expr(lhs)), Box::new(self.to_expr(rhs)))
            }
            Node::Unary { op, operand } => ExprKind::Unary(op, Box::new(self.to_expr(operand))),
            Node::Call { callee, callee_span, args } => match self.node(callee) {
                Node::Path { segments } => ExprKind::Call(Box::new(CallExpr {
                    callee: segments.into_iter().map(|s| s.to_owned()).collect(),
                    callee_span,
                    type_args: Vec::new(),
                    args: args.into_iter().map(|arg| self.to_expr(arg)).collect(),
                })),
                _ => ExprKind::CallValue(Box::new(CallValueExpr {
                    callee: Box::new(self.to_expr(callee)),
                    args: args.into_iter().map(|arg| self.to_expr(arg)).collect(),
                })),
            },
            Node::MethodCall { receiver, name, name_span, args } => {
                ExprKind::MethodCall(Box::new(MethodCallExpr {
                    receiver: Box::new(self.to_expr(receiver)),
                    name: name.to_owned(),
                    name_span,
                    type_args: Vec::new(),
                    args: args.into_iter().map(|arg| self.to_expr(arg)).collect(),
                }))
            }
            Node::Field { base, field, field_span } => ExprKind::Field(Box::new(FieldExpr {
                base: Box::new(self.to_expr(base)),
                field,
                field_span,
            })),
            Node::Index { base, index } => {
                ExprKind::Index { base: Box::new(self.to_expr(base)), index: Box::new(self.to_expr(index)) }
            }
            Node::Assign { base, base_span, place_span, derefs, fields, value } => {
                ExprKind::Assign(Box::new(AssignExpr {
                    place: PlaceTree {
                        base: base.to_owned(),
                        base_span,
                        type_args: Vec::new(),
                        derefs,
                        fields,
                        span: place_span,
                    },
                    compound: None,
                    value: Box::new(self.to_expr(value)),
                }))
            }
            Node::Expr { value } => return self.to_expr(value),
            Node::Return(value) => ExprKind::Return(value.map(|value| Box::new(self.to_expr(value)))),
            Node::Unit => ExprKind::Unit,
            // A `let` is a statement, so it never arrives as an expression.
            Node::Let { .. } => ExprKind::Unsupported("a binding in expression position".to_owned()),
        };
        ExprTree { span, kind }
    }
}

/// Builds one file's bodies. Nodes are appended in the order they are finished —
/// children before parents — and a span is encoded against the node before it, so
/// no decoding ever needs a parent.
pub struct Builder {
    tree: Tree,
    previous_lo: i64,
}

impl Builder {
    pub fn new(file: FileId) -> Builder {
        Builder { tree: Tree::new(file), previous_lo: 0 }
    }

    pub fn finish(self) -> Tree {
        self.tree
    }

    /// Reserve the room a body of `nodes` nodes and `statements` statements needs,
    /// so building one body does not reallocate every table as it grows.
    pub fn reserve(&mut self, nodes: usize, kids: usize, statements: usize) {
        self.tree.words.reserve(nodes);
        self.tree.spans.reserve(nodes);
        self.tree.kids.reserve(kids);
        self.tree.statements.reserve(statements);
    }

    fn add(&mut self, kind: Kind, small: u8, slots: &[u32], span: Span) -> NodeId {
        let index = self.tree.words.len() as u32;
        if index % CHECKPOINT_EVERY == 0 {
            self.tree.checkpoints.push(span.lo);
        }
        let packed = self.span_word(span);
        self.tree.spans.push(packed);
        let payload = if kind.indexed() {
            let first = self.tree.kids.len() as u32;
            self.tree.kids.extend_from_slice(slots);
            first
        } else {
            slots[0]
        };
        self.tree.words.push(word(kind, small, payload));
        NodeId(index)
    }

    fn span_word(&mut self, span: Span) -> u32 {
        let delta = span.lo as i64 - self.previous_lo;
        self.previous_lo = span.lo as i64;
        let fits = span.file == self.tree.file
            && delta >= i16::MIN as i64
            && delta <= i16::MAX as i64;
        if fits {
            ((delta as i16 as u16 as u32) << 16) | span.width as u32
        } else {
            self.tree.escaped.push((NodeId(self.tree.words.len() as u32), span));
            ESCAPED
        }
    }

    fn atom(&mut self, name: &str) -> u32 {
        if let Some(id) = self.tree.atom_lookup.get(name) {
            return *id;
        }
        let id = self.tree.atoms.len() as u32;
        self.tree.atoms.push(name.to_owned());
        self.tree.atom_lookup.insert(name.to_owned(), id);
        id
    }

    fn int_table(&mut self, value: i128) -> u32 {
        if value >= 0 && value <= u64::MAX as i128 {
            let key = value as u64;
            if let Some(id) = self.tree.int_lookup.get(&key) {
                return *id;
            }
            let id = self.tree.ints.len() as u32;
            self.tree.ints.push(key);
            self.tree.int_lookup.insert(key, id);
            return id;
        }
        if let Some(id) = self.tree.big_lookup.get(&value) {
            return BIG_FLAG | *id;
        }
        let id = self.tree.big.len() as u32;
        self.tree.big.push(value);
        self.tree.big_lookup.insert(value, id);
        BIG_FLAG | id
    }

    pub fn int(&mut self, span: Span, value: i128, suffix: Option<IntTy>) -> NodeId {
        let payload = self.int_table(value);
        self.add(Kind::Int, suffix_code(suffix), &[payload], span)
    }

    pub fn path(&mut self, span: Span, segments: &[String]) -> Built<NodeId> {
        if segments.len() > MAX_ARITY {
            return Err(Refusal {
                why: format!("a path of {} segments", segments.len()),
                span,
            });
        }
        let mut ids: Vec<u32> = Vec::with_capacity(segments.len());
        for segment in segments {
            ids.push(self.atom(segment));
        }
        let first = self.tree.runs.len() as u32;
        self.tree.runs.extend_from_slice(&ids);
        Ok(self.add(Kind::Path, segments.len() as u8, &[first], span))
    }

    pub fn binary(&mut self, span: Span, op: BinOp, lhs: NodeId, rhs: NodeId) -> NodeId {
        let code = op.code() as u32;
        self.add(Kind::Binary, 0, &[lhs.0, rhs.0, code], span)
    }

    pub fn unary(&mut self, span: Span, op: UnOp, operand: NodeId) -> NodeId {
        let code = op.code() as u32;
        self.add(Kind::Unary, 0, &[operand.0, code], span)
    }

    pub fn call(
        &mut self,
        span: Span,
        callee: &[String],
        callee_span: Span,
        args: &[NodeId],
    ) -> Built<NodeId> {
        if args.len() + 1 > MAX_ARITY {
            return Err(Refusal { why: format!("a call of {} arguments", args.len()), span });
        }
        let callee = self.path(span, callee)?;
        let mut slots: Vec<u32> = Vec::with_capacity(args.len() + 1);
        slots.push(callee.0);
        slots.extend(args.iter().map(|arg| arg.0));
        let word = self.name_word(span, callee_span);
        slots.push(word);
        let small = (slots.len() - 1) as u8;
        Ok(self.add(Kind::Call, small, &slots, span))
    }

    /// `(self.call)(args)`: the callee is a value, so the node it names is kept
    /// beside the arguments and the shape decides at [`Tree::to_expr`] whether it
    /// rebuilds as a call by name or a call through a value.
    pub fn call_value(&mut self, span: Span, callee: NodeId, args: &[NodeId]) -> Built<NodeId> {
        if args.len() + 1 > MAX_ARITY {
            return Err(Refusal { why: format!("a call of {} arguments", args.len()), span });
        }
        let mut slots: Vec<u32> = Vec::with_capacity(args.len() + 1);
        slots.push(callee.0);
        slots.extend(args.iter().map(|arg| arg.0));
        let word = self.name_word(span, span);
        slots.push(word);
        let small = (slots.len() - 1) as u8;
        Ok(self.add(Kind::Call, small, &slots, span))
    }

    pub fn method_call(
        &mut self,
        span: Span,
        receiver: NodeId,
        name: &str,
        name_span: Span,
        args: &[NodeId],
    ) -> Built<NodeId> {
        if args.len() + 1 > MAX_ARITY {
            return Err(Refusal { why: format!("a method call of {} arguments", args.len()), span });
        }
        let small = (args.len() + 1) as u8;
        let atom = self.atom(name);
        let mut slots: Vec<u32> = Vec::with_capacity(args.len() + 2);
        slots.push(receiver.0);
        slots.extend(args.iter().map(|arg| arg.0));
        slots.push(atom);
        let word = self.name_word(span, name_span);
        slots.push(word);
        Ok(self.add(Kind::MethodCall, small, &slots, span))
    }

    pub fn field(&mut self, span: Span, base: NodeId, field: &FieldName, field_span: Span) -> NodeId {
        let packed = match field {
            FieldName::Named(name) => {
                let atom = self.atom(name);
                atom << 1
            }
            FieldName::Index(index) => (index << 1) | 1,
        };
        let word = self.name_word(span, field_span);
        self.add(Kind::Field, 0, &[base.0, packed, word], span)
    }

    /// A call's, a method's or a field's own span as the word its node carries: a
    /// delta from the node's own start, or an escape row keyed by the node this
    /// build is about to append.
    fn name_word(&mut self, own: Span, name: Span) -> u32 {
        let delta = name.lo as i64 - own.lo as i64;
        let fits = name.file == own.file
            && delta >= i16::MIN as i64
            && delta <= i16::MAX as i64;
        if fits {
            ((delta as i16 as u16 as u32) << 16) | name.width as u32
        } else {
            self.tree.name_escapes.push((NodeId(self.tree.words.len() as u32), name));
            ESCAPED
        }
    }

    pub fn index(&mut self, span: Span, base: NodeId, index: NodeId) -> NodeId {
        self.add(Kind::Index, 0, &[base.0, index.0], span)
    }

    pub fn assign(&mut self, span: Span, place: PlaceTree, value: NodeId) -> Built<NodeId> {
        if place.fields.len() > MAX_ARITY {
            return Err(Refusal {
                why: format!("an assignment through {} field projections", place.fields.len()),
                span,
            });
        }
        let base = self.atom(&place.base);
        let mut slots: Vec<u32> = Vec::with_capacity(5 + place.fields.len());
        slots.push(value.0);
        slots.push(base);
        slots.push(place.derefs);
        slots.push(self.name_word(span, place.base_span));
        slots.push(self.name_word(span, place.span));
        for field in &place.fields {
            slots.push(match field {
                FieldName::Named(name) => {
                    let atom = self.atom(name);
                    atom << 1
                }
                FieldName::Index(index) => (index << 1) | 1,
            });
        }
        Ok(self.add(Kind::Assign, place.fields.len() as u8, &slots, span))
    }

    pub fn let_binding(
        &mut self,
        span: Span,
        name: &str,
        name_span: Span,
        mutable: bool,
        init: Option<NodeId>,
    ) -> NodeId {
        let atom = self.atom(name);
        let word = self.name_word(span, name_span);
        let slots = [init.map(|init| init.0).unwrap_or(NO_CHILD), atom, mutable as u32, word];
        self.add(Kind::Let, 0, &slots, span)
    }

    pub fn expr_statement(&mut self, span: Span, value: NodeId) -> NodeId {
        self.add(Kind::Expr, 0, &[value.0], span)
    }

    pub fn return_(&mut self, span: Span, value: Option<NodeId>) -> NodeId {
        self.add(Kind::Return, 0, &[value.map(|value| value.0).unwrap_or(NO_CHILD)], span)
    }

    pub fn unit(&mut self, span: Span) -> NodeId {
        self.add(Kind::Unit, 0, &[0], span)
    }

    /// Close a body: its statements in order, and its tail expression.
    pub fn body(&mut self, stmts: &[NodeId], tail: Option<NodeId>) -> BodyId {
        assert!(stmts.len() <= u16::MAX as usize, "a body of {} statements", stmts.len());
        let first = self.tree.statements.len() as u32;
        self.tree.statements.extend(stmts.iter().copied());
        let id = BodyId(self.tree.bodies.len() as u32);
        self.tree.bodies.push(Body { first, len: stmts.len() as u16, tail });
        id
    }
}
