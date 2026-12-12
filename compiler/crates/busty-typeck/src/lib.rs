//! Type checking: one item at a time, over an index that is crate-wide.
//!
//! The measured case for this shape is `docs/typeck-per-item.md`: the window rustc
//! spends on `type_check_crate` is 659.4 MB at 1M lines and 42.0% of it is
//! `coherence_checking`, but the part a per-item check cannot drop is only the
//! impl/coherence index — **3.3 MB** at its smallest (R1–R3: an impl key table at
//! 84 B per impl, a per-trait impl list at 12 B, impl spans at 8 B, over 31,986
//! counted impls), **7.2–9.1 MB** in rustc's own shapes, 6.6–18.2 at the ±2x
//! ceiling. Those per-impl bytes are judgement (layout arithmetic); the impl count
//! is measured; the 3.41 MB type surface it is keyed in is the store's own
//! `types` row.
//!
//! So the fused order is: register, check coherence once, then check → MIR → drop
//! one item at a time. What the check may hold per item is one body's state,
//! 18.03 kB typical and 201.1 kB at the largest measured body.
//!
//! ## What this checker accepts
//!
//! Function parameters and return types, typed and inferred locals, integer and
//! float arithmetic, comparison, logical operators, ordinary calls (recursive and
//! across items), `if`/`else`, `while`, `loop`, `break`/`continue`, early `return`,
//! assignment to `mut` locals, and `println!` of integers. Local inference is the
//! integer/float literal variable rustc has: an unsuffixed literal unifies with
//! the type expected of it and falls back to `i32`/`f64` exactly as rustc's
//! fallback does.
//!
//! Everything else is a **coded refusal** naming what it met: `BUSTY002` for a
//! construct this compiler does not implement, and rustc's own code where the
//! error is rustc's (`E0308` mismatch, `E0061` wrong arity, `E0425` unknown name,
//! `E0384` assignment to an immutable binding, `E0268` `break` outside a loop,
//! `E0317` an `if` missing its `else`, `E0277` a binary operator that does not
//! apply to its operands). A false acceptance corrupts a program, so a gap in the
//! checker is never expressed as a pass.

mod iter;

use busty_diag::{Code, Diags};
use busty_resolve::{ModuleId, Namespace, Resolution};
use busty_span::{Footprint, Span};
use busty_store::{
    def_sig, AdtDef, AdtKind, CallKind, Capture, DefId, ElemTy, FieldName, FloatTy, FnSig, IntTy, Store, Ty,
};
use busty_syntax::{
    AssignExpr, ArmTree, BinOp, BodyTree, CallExpr, CastExpr, ClosureExpr, ExprKind, ExprTree, FieldExpr, FmtExpr,
    FmtPiece, FmtTarget, ForExpr, IfExpr, LetPatStmt, LetStmt, LoopExpr, MacroExpr, MatchExpr, MethodCallExpr, PatTree,
    PathExpr, QualifiedPathExpr, StmtForm, StmtTree, StructLitExpr, TySrc, UnOp, Vis, WhileExpr,
};

pub use busty_store::BodyId;

pub type LocalId = u32;

/// The `Vec` methods `std` has and this build does not. Each is refused by name
/// under `BUSTY002` — a surface not implemented yet — rather than answered with
/// `E0599`, "no method named … for `Vec<T>`", which would be a false statement
/// about `std`'s own type. An item absent from this list still gets `E0599`, which
/// is what a misspelling deserves.
/// The `std::process::Command` methods this build does not have. They are
/// refused by name rather than as `E0599`, because rustc has every one of them
/// and a build system reading "no such method" would be told something untrue:
/// `spawn` hands back a `Child` this build has no type for, `current_dir` and
/// `envs`/`env_clear` are wire-ups the child's description does not carry. `stdin`,
/// `stdout`, `stderr`, `status`, `env_remove` and `output` are the ones it does.
const UNIMPLEMENTED_COMMAND_METHODS: [&str; 5] = [
    "spawn",
    "spawn_and_wait",
    "current_dir",
    "envs",
    "env_clear",
];

/// The `std::path` and `std::ffi` methods a build script may reach for that this
/// build does not have. Named here rather than left to `E0599`, which would tell
/// the reader no such method exists on a type that has it in rustc's library: a
/// call to one is `BUSTY002`, "not built yet", which is what a build system reads
/// as a gap rather than a mistake.
const UNIMPLEMENTED_TEXT_METHODS: [&str; 19] = [
    "as_os_str",
    "to_path_buf",
    "components",
    "iter",
    "ancestors",
    "file_stem",
    "set_extension",
    "with_file_name",
    "push",
    "pop",
    "starts_with",
    "ends_with",
    "canonicalize",
    "symlink_metadata",
    "read_dir",
    "metadata",
    "into_string",
    "to_string_lossy",
    "as_bytes",
];

/// The `Option` methods rustc has and this build does not. Like the `Vec` list,
/// these are named so a call is `BUSTY002`, "not built yet" — which a build system
/// reads as a gap — rather than `E0599`, which would say no such method exists on
/// a type that has it in rustc's library.
const UNIMPLEMENTED_OPTION_METHODS: [&str; 18] = [
    "or_else",
    "or",
    "filter_map",
    "flatten",
    "take",
    "replace",
    "insert",
    "get_or_insert",
    "get_or_insert_with",
    "as_ref",
    "as_mut",
    "iter",
    "iter_mut",
    "zip",
    "xor",
    "inspect",
    "cloned",
    "copied",
];

const UNIMPLEMENTED_VEC_METHODS: [&str; 18] = [
    "is_empty",
    "insert",
    "remove",
    "retain",
    "resize",
    "truncate",
    "drain",
    "split_off",
    "first",
    "get",
    "get_mut",
    "as_slice",
    "as_mut_slice",
    "sort_by",
    "reverse",
    "swap",
    "contains",
    "dedup",
];

/// What a body's check produced, and what MIR construction consumes. It is
/// dropped as soon as the body's MIR exists.
pub struct CheckedBody {
    pub owner: DefId,
    pub body: BodyId,
    /// The body's own type: the tail expression's, or `()`.
    pub ty: Ty,
    pub sig: FnSig,
    /// Every local, parameters first, then each binding in source order.
    pub locals: Vec<LocalDecl>,
    pub params: Vec<LocalId>,
    pub block: TBlock,
    /// The row of [`Store::closures`] this body belongs to, for the body of a
    /// closure and `None` for an item's.
    pub closure: Option<u32>,
    /// The open generic arguments this body's types were written in: the creating
    /// body's prefix plus whatever the body itself opened. A closure in a closure is
    /// finalised against the same space its own types were written in, not against
    /// its parent's — the two differ as soon as either body opens an argument. Empty
    /// for an item's body, whose space the item pass passes in instead.
    pub generic: Vec<(Option<Ty>, Span)>,
    /// The closure bodies this body's check produced — its own, and one level down
    /// for a closure written inside a closure. Each is a body of its own, with its
    /// shim def as its owner, and the item pass emits it like any other.
    pub closures: Vec<CheckedBody>,
}

#[derive(Clone, Debug)]
pub struct LocalDecl {
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub param: bool,
    pub span: Span,
    /// The id of the block this binding was declared in. A name is visible in
    /// that block and in the blocks nested inside it, never in a sibling: two
    /// branches of one `if` are two scopes at the same nesting depth, and a
    /// depth counter made them one scope.
    pub scope: usize,
    /// Whether this binding's value has been moved into something else. Only a
    /// struct or an enum moves — a number, a `bool` and a reference are `Copy` —
    /// and an assignment puts a new value back.
    pub moved: bool,
    /// Whether this binding definitely holds a value here. A parameter and a
    /// `let x = …` are initialized where they are declared; a `let x;` is not,
    /// and a read before an assignment on every path that reaches it is rustc's
    /// E0381. A branch joins the two the other way round from a move: a binding
    /// is initialized after it only when *both* paths initialized it.
    pub init: bool,
    /// Whether any assignment to this binding has been checked, on any path. It
    /// is what tells a read of a binding nothing has written yet (`isn't
    /// initialized`) from one a path skipped (`is possibly-uninitialized`),
    /// which is the wording rustc uses for each.
    pub assigned: bool,
    /// Whether the binding was declared with neither a type nor an initializer,
    /// so its type is the first assignment's. Reading it before that is E0381 and
    /// leaving the body without it is E0282.
    pub untyped: bool,
}

/// A checked block: its statements, its tail value, and the type it has.
#[derive(Clone, Debug)]
pub struct TBlock {
    pub stmts: Vec<TStmt>,
    pub tail: Option<Box<TExpr>>,
    pub ty: Ty,
    /// Whether every path through the block leaves before its end. The block's
    /// type does not carry this: an arm's `!` is unified with the type it fills,
    /// so `{ return; }` in an arm reads as `()`. The move-flag join needs the
    /// shape, so the block keeps what the check read before unification.
    pub diverges: bool,
}

#[derive(Clone, Debug)]
pub enum TStmt {
    /// A binding. `init` is `None` for `let x;`: the slot exists and holds
    /// nothing until a later assignment stores into it.
    Let { local: LocalId, init: Option<TExpr> },
    /// A `let` that binds a pattern: `let [a, b] = …;`, or a refutable one with
    /// an `else` clause. `otherwise` is that clause, which the checker required
    /// to diverge when the pattern does not cover every value.
    LetPat { pattern: TPat, init: TExpr, otherwise: Option<TExpr> },
    Expr(TExpr),
}

#[derive(Clone, Debug)]
pub struct TExpr {
    pub ty: Ty,
    pub span: Span,
    pub kind: TExprKind,
}

/// What the checked trees cost per node, in the basis the parse census uses.
///
/// `bustc` holds three trees per body — the parsed one, this one, and the MIR —
/// and the parse census prices only the first. These are the widths of the
/// second, which is the one the checker builds from the first: whether shrinking
/// the parse tree is worth anything downstream depends on whether this shape is
/// a node of its own or three (`TExpr` inline in `TStmt`, `TStmt` in `TBlock`).
pub fn sizes() -> Vec<(&'static str, usize)> {
    vec![
        ("typed_expr", std::mem::size_of::<TExpr>()),
        ("typed_expr_kind", std::mem::size_of::<TExprKind>()),
        ("typed_stmt", std::mem::size_of::<TStmt>()),
        ("typed_block", std::mem::size_of::<TBlock>()),
        ("typed_place", std::mem::size_of::<TPlace>()),
        ("typed_pat", std::mem::size_of::<TPat>()),
    ]
}

/// One projection out of a place. `Field` carries the index in the ADT's LLVM
/// struct, which is what the layout fixed at registration; `Deref` walks through a
/// reference, which is how `self.x` reads `x` out of `&self`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TProjection {
    Deref,
    Field(u32),
}

/// One assignable place: a local, then a chain of projections.
#[derive(Clone, Debug)]
pub struct TPlace {
    pub local: LocalId,
    pub projections: Vec<TProjection>,
}

#[derive(Clone, Debug)]
pub enum TExprKind {
    /// An integer literal, kept at full width so a range check against its
    /// resolved type is exact; codegen narrows it to the type's own width.
    Int(i128),
    Float(f64),
    Bool(bool),
    /// A `char` literal, by its scalar value.
    Char(u32),
    Local(LocalId),
    /// A place read through at least one projection (`p.x`, `self.inner.n`).
    Read { place: TPlace },
    /// `(a, b, c)`: a tuple value built from its elements in order. It is an
    /// aggregate with no tag, exactly as a struct is, and codegen builds it with
    /// one `insertvalue` per element.
    Tuple(Vec<TExpr>),
    /// A field read whose base is a value rather than a place: `P { x: 1 }.x`,
    /// `make().x`. The base is materialised into a temporary and the field read
    /// out of it.
    ReadField { base: Box<TExpr>, deref: bool, index: u32 },
    /// `*expr` where the expression is a value rather than a place:
    /// `*m.lock().unwrap()`. The base is materialised into a temporary, and
    /// `via_field` says the value is one of the standard library's smart pointers
    /// — one word holding the address of what it points at — so the read steps
    /// through the pointer word first.
    DerefRead { base: Box<TExpr>, via_field: bool },
    /// `&place` / `&mut place`.
    Borrow { place: TPlace, mutable: bool },
    /// `*p`: the value at an address. Over a reference it is the pointee; over a
    /// raw pointer it is the read an `unsafe` block exists to permit.
    Deref(Box<TExpr>),
    /// `*p = v`: the write through an address, the mirror of [`Self::Deref`].
    DerefAssign { ptr: Box<TExpr>, value: Box<TExpr> },
    /// `value as T`, over the conversions this build lowers: between numbers, a
    /// number to a pointer, a pointer to a number, and one pointer to another.
    Cast { value: Box<TExpr>, to: Ty },
    /// `&literal`: the value in a slot of its own, whose address is the borrow.
    TempRef { value: Box<TExpr>, mutable: bool },
    /// `s.get(i)` / `s.get_unchecked(i)`: the address of `s[i]` without the panic
    /// a plain index makes. `checked` is whether an absent element is a `None`
    /// (`get`) or the caller has promised the index is in bounds
    /// (`get_unchecked`).
    SliceGet { base: TPlace, index: Box<TExpr>, elem: ElemTy, checked: bool },
    /// The data word of a slice value: the address its first element lives at.
    /// One word of the fat pointer, read as the array reference a
    /// `try_into` to `[T; N]` hands back when the length agrees.
    SliceDataPtr { value: Box<TExpr> },
    /// `&a[i]` / `&mut a[i]`: the address of one element of a place, bounds
    /// checked exactly as an index read is. An indexed place has no
    /// `TProjection` — the index is a runtime value — so the borrow carries
    /// the base place and the index instead of folding into `Borrow`.
    IndexRef { base: TPlace, index: Box<TExpr>, mutable: bool },
    /// `o.unwrap_or(d)`: `d` when the option is empty, the payload otherwise. Both
    /// a `get`'s `Option<&T>` and a `checked_*`'s `Option<iN>` are this shape.
    UnwrapOr { value: Box<TExpr>, default: Box<TExpr> },
    /// An integer's own method — `wrapping_shr`, `checked_add`, `trailing_zeros` —
    /// over one operand and, for the binary ones, a second.
    IntMethod { op: IntMethod, value: Box<TExpr>, arg: Option<Box<TExpr>> },
    /// `ptr.add(n)` / `ptr.offset(n)` / `ptr.wrapping_add(n)`: the address
    /// `n` elements on, signedness `offset`'s included. The element is the
    /// pointer's own; a byte offset is the caller's `as *const u8` already.
    PtrOffset { value: Box<TExpr>, count: Box<TExpr> },
    /// `ptr::copy[_nonoverlapping](src, dst, count)`: `count` elements copied
    /// from `src` to `dst`. `overlapping` is the `copy` spelling, whose regions
    /// may overlap (a `memmove`); the other promises they do not (a `memcpy`).
    PtrCopy { src: Box<TExpr>, dst: Box<TExpr>, count: Box<TExpr>, overlapping: bool },
    /// `[a, b, c]`: every element, in source order.
    Array(Vec<TExpr>),
    /// `[value; len]`: one value, repeated a length the checker folded.
    Repeat { value: Box<TExpr>, len: u64 },
    /// `base[index]`, bounds-checked at run time. `base` is a place and `index` an
    /// integer; the element type is this expression's own type.
    Index { base: TPlace, index: Box<TExpr> },
    /// `base[index] = value`: the same bounds check, then the write.
    IndexAssign { base: TPlace, index: Box<TExpr>, value: Box<TExpr> },
    /// `arr.len()` / `slice.len()`: the length as a `usize`, of the receiver's
    /// place or of a temporary holding it.
    Len(Box<TExpr>),
    /// `s.as_bytes()`: a `&str` read as the bytes it is. The two are the same fat
    /// pointer — a data address and a length — so nothing moves; the type is what
    /// changes.
    StrAsBytes(Box<TExpr>),
    /// `String::new()`: no buffer, no length, no capacity.
    StringNew,
    /// `String::from(s)`: a buffer holding a copy of the `&str`'s bytes.
    StringFrom(Box<TExpr>),
    /// `s.push_str(t)` / `s.push(c)`: bytes appended at the length, growing the
    /// buffer first when it is full. The same three words a `Vec` is.
    StringPushStr { base: TPlace, value: Box<TExpr> },
    StringPushChar { base: TPlace, value: Box<TExpr> },
    /// `s.as_str()` / `s.as_bytes()`: the buffer and its length, as the fat
    /// pointer a `&str` or a `&[u8]` is. Nothing is copied.
    StringView { base: TPlace, bytes: bool },
    /// The same view of a text value that is not in a place of its own — an
    /// `OsString` that came out of `Option::unwrap`, a `String` a `format!` built.
    /// The value is materialised into a temporary and the view taken of that
    /// temporary's field, which is what `field` names: nothing for a `String`,
    /// its only member for the four `std::ffi`/`std::path` types.
    StrViewOf { value: Box<TExpr>, field: Option<u32> },
    /// `a + b` where `a` is a `String`: the left side's buffer grown by the right
    /// side's bytes, and the left side as the result. `a` is moved, as rustc's
    /// `Add<&str> for String` takes it by value.
    StringAdd { value: Box<TExpr>, bytes: Box<TExpr> },
    /// `&arr` / `&mut arr` as a slice: the array's place, its element, and the
    /// length the array's type fixed.
    MakeSlice { place: TPlace, mutable: bool, elem: ElemTy, len: u64 },
    /// `&arr[start..end]` / `&arr[start..=end]` / `&arr[..]`: a subslice, with both
    /// ends checked against the base's length at run time. A missing end is the
    /// base's own length.
    SliceRange { base: TPlace, start: Option<Box<TExpr>>, end: Option<Box<TExpr>>, inclusive: bool, elem: ElemTy },
    /// A string literal: its text, which the backend writes as one constant.
    Str(String),
    /// `()`, the unit value.
    Unit,
    /// `operand?`: the operand's `Ok` payload, or its `Err` returned from the
    /// enclosing body. The error type is the body's own — this build has no
    /// `From` conversion — and the checker is where that is enforced.
    Try { operand: Box<TExpr>, ok: u32, err: u32 },
    /// `for var in start..end { body }`: the counter is a local, incremented at
    /// the head so a `continue` still steps it. `reversed` is `(start..end).rev()`:
    /// the counter starts at the last value and steps down to `start`.
    ForRange { var: LocalId, start: Box<TExpr>, end: Box<TExpr>, inclusive: bool, reversed: bool, body: TBlock },
    /// `for var in slice { body }`. `by_ref` says `var` is a pointer to each
    /// element (a struct's binding, as rustc's is) rather than a copy of it (a
    /// scalar's, which a copy reads the same and which this build has no `&T` for).
    ForSlice { var: LocalId, slice: Box<TExpr>, by_ref: bool, body: TBlock },
    /// `for var in read_dir(…)`. There is no `Iterator` trait in this build, so a
    /// directory is the one non-sequence a `for` loop walks: the loop reads one
    /// entry per turn through the `ReadDirNext` intrinsic and ends when it reports
    /// the directory is finished. `result` is the `Result<DirEntry, Error>` the
    /// binding holds, which the checker built because the backend cannot
    /// instantiate a type.
    ForReadDir { var: LocalId, iter: Box<TExpr>, result: Ty, ok: u32, err: u32, body: TBlock },
    /// `for part in text.split(c)`: each turn's `Split::next`, answered as the
    /// `Option<&str>` it is and bound as a `&str`.
    ForSplit { var: LocalId, split: Box<TExpr>, body: TBlock },
    /// `for c in s.chars()`: the Unicode scalar values of a `&str`, decoded one at
    /// a time. There is no `Iterator` trait in this build and no adapter chain, so
    /// `chars` is a `for` shape of its own rather than a value: a `chars()` outside
    /// a `for` head is refused by name. The decode is the backend's, because it is
    /// the one place a scalar is assembled from several bytes.
    ForChars { var: LocalId, string: Box<TExpr>, body: TBlock },
    /// A `Vec` where one is made: `Vec::new()` allocates nothing, and
    /// `Vec::with_capacity(n)` allocates room for exactly `n` elements. The element
    /// type is the annotation's, because neither form carries one of its own —
    /// rustc's E0282 is what a program without one gets here too.
    VecNew { elem: ElemTy, capacity: Option<Box<TExpr>> },
    /// `vec![a, b, c]` / `vec![x; n]`: a vector built from its elements in
    /// order. The element type is the first element's (or the annotation's
    /// for the empty form); `repeat` is the count expression for `vec![x; n]`.
    VecLit { elem: ElemTy, items: Vec<TExpr>, repeat: Option<Box<TExpr>> },
    /// `v.push(x)`: the value goes at the length and the buffer grows first when
    /// the length has caught the capacity.
    VecPush { base: TPlace, value: Box<TExpr> },
    /// `v.capacity()`: how many elements the buffer has room for.
    Capacity(Box<TExpr>),
    /// `v.pop()`: the last element, and whether there was one. The result is an
    /// `Option<T>`, which `is_some`/`is_none` reads here and nothing else does.
    VecPop(Box<TExpr>),
    /// `v.next()`: the first element and the rest left behind, which is what a
    /// materialised iterator's cursor step consumes.
    VecNext(Box<TExpr>),
    /// `v.clear()`: the live elements' glue, and the length set to 0. The buffer
    /// stays, so the next `push` reuses it.
    VecClear(TPlace),
    /// `Some(value)`: the tag set and the payload written.
    Some(Box<TExpr>),
    /// `None`: the tag alone. The payload's type is the option's.
    None { elem: ElemTy },
    /// `o.unwrap_or(default)`: the payload, or the default when the tag is unset.
    OptionUnwrapOr { option: Box<TExpr>, default: Box<TExpr> },
    /// `o.unwrap_or_else(f)`: the payload, or `f()`. The closure is built where
    /// the call is written and run only where there is no payload.
    OptionUnwrapOrElse { option: Box<TExpr>, closure: Box<TExpr> },
    /// `o.filter(f)`: the same `Option` when the predicate holds of its payload,
    /// and `None` otherwise. The predicate is called only where there is a payload.
    OptionFilter { option: Box<TExpr>, predicate: Box<TExpr> },
    /// `o.map(f)`: `Some(f(payload))` where there is a payload, else `None`.
    /// The function runs only where there is a payload; `U` is its return.
    OptionMap { option: Box<TExpr>, f: Box<TExpr> },
    /// `r.map(f)`: `Ok(f(value))` where the `Result` is `Ok`, else the `Err`
    /// carried through whole.
    ResultMap { value: Box<TExpr>, f: Box<TExpr> },
    /// `r.map_err(f)`: `Err(f(error))` where the `Result` is `Err`, else the
    /// `Ok` carried through whole.
    ResultMapErr { value: Box<TExpr>, f: Box<TExpr> },
    /// `o.and_then(f)`: `f(payload)` where there is a payload, else `None`.
    OptionAndThen { option: Box<TExpr>, f: Box<TExpr> },
    /// `o.ok_or(e)`: `Ok(payload)` where there is a payload, else `Err(e)`.
    OptionOkOr { option: Box<TExpr>, err: Box<TExpr> },
    /// `r.and_then(f)`: `f(value)` where `Ok`, else the `Err` carried through.
    ResultAndThen { value: Box<TExpr>, f: Box<TExpr> },
    /// `r.unwrap_or_else(f)`: the `Ok` payload, or `f(error)`.
    ResultUnwrapOrElse { value: Box<TExpr>, f: Box<TExpr> },
    /// `s.trim()`: the text with ASCII whitespace stripped from both ends.
    StrTrim(Box<TExpr>),
    /// `s.starts_with(p)` / `ends_with(p)` / `contains(p)`: a byte-wise test
    /// over the `&str`'s bytes. `kind` is 0, 1, 2 respectively.
    StrTest { base: Box<TExpr>, pat: Box<TExpr>, kind: u8 },
    /// `v.extend(o)`: every element of `o` pushed onto `v`.
    VecExtend { base: TPlace, other: Box<TExpr> },
    /// `v.sort()`: the live elements bubble-sorted in place (primitive order).
    VecSort { base: TPlace, elem: ElemTy },
    /// `c.into_owned()`: the owned `String` — the owned half, or a copy of the
    /// borrowed text.
    CowIntoOwned(Box<TExpr>),
    /// `s.replace(from, to)` / `String::replace`: the text with every
    /// occurrence replaced. `base` is the `&str` view or the `String` value.
    StrReplace { base: Box<TExpr>, from: Box<TExpr>, to: Box<TExpr> },
    /// `s.to_string()` on a `&str`: a copy of the text as a `String`.
    StrToString(Box<TExpr>),
    /// A float's own method (`to_bits`, `abs`): bits out, or the magnitude.
    FloatMethod { op: FloatMethod, value: Box<TExpr> },
    /// `f32::from_bits(u)` / `f64::from_bits(u)`: the float those bits name.
    FloatFromBits { value: Box<TExpr>, float: busty_store::FloatTy },
    /// `std::panic::catch_unwind(f)`: `Ok(f())`, or `Err` when `f` panics.
    /// `payload` is the `Ok` type's element, or `Unit` for a `()`. The error
    /// half carries no payload a caller reads: rustc's `Box<dyn Any>` is
    /// refused at the call rather than represented.
    CatchUnwind { f: Box<TExpr>, ok: u32, err: u32 },
    /// `BTreeMap::new()`: the key and value types come from the annotation.
    BTreeNew { key: Ty, value: Ty },
    /// `m.insert(k, v)`: the replaced value, or `None` when the key was new.
    BTreeInsert { map: TPlace, map_ty: Ty, key: Box<TExpr>, value: Box<TExpr> },
    /// `m.get(k)` / `m.get_mut(k)`: an `Option` over the stored value's address.
    BTreeGet { map: TPlace, map_ty: Ty, key: Box<TExpr>, mutable: bool },
    /// `m.contains_key(k)`.
    BTreeContains { map: TPlace, map_ty: Ty, key: Box<TExpr> },
    /// `m.remove(k)`: the removed value, or `None`.
    BTreeRemove { map: TPlace, map_ty: Ty, key: Box<TExpr> },
    /// `m.len()`.
    BTreeLen(Box<TExpr>),
    /// `m.entry(k)`: the block and the key, held until `or_insert` writes in
    /// sorted position.
    BTreeEntryNew { map: TPlace, map_ty: Ty, key: Box<TExpr>, entry: Ty },
    /// `e.or_insert(v)`: the stored value's address.
    BTreeOrInsert { entry: Box<TExpr>, value: Box<TExpr> },
    /// `m.iter()`: a borrow of the map, which a `for` loop walks in key order.
    /// `next` is the running index local the loop owns.
    BTreeIter { map: TPlace, map_ty: Ty, index: LocalId },
    /// A `Cow` view (`as_ref`): the borrowed text, or the owned text's view.
    CowView { value: Box<TExpr> },
    /// `o.into_iter()`: the payload as a one-item `Vec`, or an empty one.
    OptionIntoIter { option: Box<TExpr> },
    /// `a.chain(b)` over two vectors: `a`'s elements, then `b`'s.
    VecChain { first: Box<TExpr>, second: Box<TExpr> },
    /// `iter::once(v)`: a vector of one.
    VecOnce { value: Box<TExpr> },
    /// `o.is_some()` / `o.is_none()`: the tag of the `Option` a `pop` returned.
    OptionTag { value: Box<TExpr>, negated: bool },
    /// `s.split(c)`: the iterator whose `next` answers the segments between
    /// occurrences of `c`. The separator is one ASCII byte, and anything else —
    /// a wider `char`, or one computed at run time — is refused where the method
    /// is resolved, because the walk compares one byte per step.
    StrSplit { value: Box<TExpr>, sep: Box<TExpr> },
    /// `s.parse()`: the decimal digits as the integer the expectation names,
    /// or the `ParseIntError` that says they are not one. The width is the one
    /// the expression's own type names, once the expectation has settled it —
    /// and `width` is the inference variable that holds it, so a body that never
    /// settles it is refused the way rustc refuses it.
    StrParse { value: Box<TExpr>, width: u32 },
    /// `r.ok()` on this build's `Result`: the payload as an `Option`, and
    /// `None` for the error. It is its own shape because the payload moves from
    /// one enum into another, which no single instruction here does.
    Ok { value: Box<TExpr> },
    /// `o.unwrap()` on this build's `Option`: the payload, or the panic a `None`
    /// ends the process with.
    OptionUnwrap { value: Box<TExpr> },
    /// `o?` where `o` is an `Option`: its payload, or the `None` this body
    /// returns. rustc reaches this through `FromResidual`; here it is the one
    /// shape, and the residual never carries a payload in either.
    TryOption { operand: Box<TExpr> },
    /// `a == b` / `a != b` on two `Option`s of the same payload type: the tags
    /// agree and, when they are set, so do the payloads.
    OptionEq { left: Box<TExpr>, right: Box<TExpr>, negated: bool },
    /// `for var in vec { body }`, by value: each element moves into the binding and
    /// the buffer goes back to the allocator when the loop ends.
    ForVec { var: LocalId, vec: Box<TExpr>, body: TBlock },
    /// `HashMap::new()`. Neither the key's nor the value's type is written on the
    /// constructor, so both come from the annotation — rustc's E0282 otherwise.
    MapNew { key: Ty, value: Ty },
    /// `m.insert(k, v)`: the replaced value, or `None` when the key was new.
    MapInsert { map: TPlace, map_ty: Ty, key: Box<TExpr>, value: Box<TExpr> },
    /// `m.get(k)` / `m.get_mut(k)`: an `Option` over the stored value's address.
    MapGet { map: TPlace, map_ty: Ty, key: Box<TExpr>, mutable: bool },
    /// `m.contains_key(k)`.
    MapContains { map: TPlace, map_ty: Ty, key: Box<TExpr> },
    /// `m.remove(k)`: the removed value, or `None`.
    MapRemove { map: TPlace, map_ty: Ty, key: Box<TExpr> },
    /// `m.len()`.
    MapLen(Box<TExpr>),
    /// `m.entry(k)`: the block and the key, held until `or_insert` writes through
    /// them. The type is the `Entry<K, V>` instantiation the prelude declares.
    MapEntryNew { map: TPlace, map_ty: Ty, key: Box<TExpr>, entry: Ty },
    /// `e.or_insert(v)`: the stored value's address, inserted first when the key
    /// was absent.
    MapOrInsert { entry: Box<TExpr>, value: Box<TExpr> },
    /// `for (k, v) in &map { body }`: one turn per full slot, in the table's own
    /// order — which is not rustc's, and is why no program may depend on it.
    ForMap { key_var: LocalId, value_var: LocalId, map: Box<TExpr>, body: TBlock },
    /// `for (k, v) in &btree` / `btree.iter()`: the same pair bindings as
    /// `ForMap`, walked in key order over the runtime's sorted array.
    ForBTree { key_var: LocalId, value_var: LocalId, map: Box<TExpr>, body: TBlock },
    /// `m.iter()`: a borrow of the map, which is what a `for` loop walks and the
    /// only shape a `HashMap`'s iterator takes here (there is no `Iter` type).
    MapIter { map: TPlace, map_ty: Ty },
    Binary(BinOp, Box<TExpr>, Box<TExpr>),
    Unary(UnOp, Box<TExpr>),
    /// A call. `callee` is the template until the body is finalised, when the
    /// instantiation arguments in `inst` name the concrete clone a symbol is
    /// emitted for.
    Call { callee: DefId, inst: Vec<Ty>, args: Vec<TExpr> },
    /// A struct or enum value: `fields` are in the variant's declaration order,
    /// and `variant` is `Some` for an enum constructor and `None` for a struct.
    Struct { def: DefId, inst: Vec<Ty>, variant: Option<u32>, fields: Vec<TExpr> },
    /// A method call. `autoref` is `Some(mutable)` when the checker borrowed the
    /// receiver to match the method's own receiver (`p.area()` for `&self`), and
    /// `None` when the receiver already had the method's receiver type.
    MethodCall { callee: DefId, inst: Vec<Ty>, receiver: Box<TExpr>, autoref: Option<bool>, args: Vec<TExpr> },
    Match { scrutinee: Box<TExpr>, arms: Vec<TArm> },
    Assign { place: TPlace, value: Box<TExpr> },
    If { cond: Box<TExpr>, then: TBlock, otherwise: Option<Box<TExpr>> },
    While { cond: Box<TExpr>, body: TBlock },
    Loop { body: TBlock },
    Block(TBlock),
    Return(Option<Box<TExpr>>),
    Break,
    Continue,
    /// A function item used as a value: `let f = add;`. Its type is the function's
    /// own ([`Ty::FnItem`]) and the value is its address, so passing it does not
    /// copy the code.
    FnItem(DefId),
    /// A closure being built. `captures` are the places it copies or borrows, in
    /// environment-field order, and each is a local of *this* body.
    Closure { id: u32, captures: Vec<ClosureInit> },
    /// A call through a value rather than through a name: a closure, a function
    /// pointer, or a function item bound to a local. Which of the three is decided
    /// by the callee's type once the body is concrete.
    CallValue { callee: Box<TExpr>, args: Vec<TExpr> },
    /// A value that has become a function pointer: a function item, or a closure
    /// that captured nothing. The value is already the address, or the first of the
    /// closure's two words.
    CoerceFnPtr(Box<TExpr>),
    /// `Box::new(value)`: one heap allocation holding the value, whose address is
    /// the box's whole content.
    BoxNew(Box<TExpr>),
    /// `*b` where the pointee is not `Copy`: the value is moved out of the
    /// allocation and a new binding owns it, so the box is released without
    /// running the pointee's glue a second time.
    BoxTake { place: TPlace },
    /// A formatting macro: where it writes, and the ordered literal text and
    /// type-directed argument writes. The type checker chose each argument's part
    /// from its type — an intrinsic for a primitive, an impl's `fmt` for a type
    /// that implements the trait.
    Fmt { target: TFmtTarget, parts: Vec<TFmtPart> },
    /// A call to one of the shipped `core::fmt` leaves the compiler lowers itself.
    Intrinsic { id: busty_resolve::Intrinsic, receiver: Option<Box<TExpr>>, args: Vec<TExpr> },
    /// A panic: the message is the text the program prints before it exits 101.
    Panic { message: String },
    /// `value as dyn Trait`: build a trait object out of a value that is already
    /// one word — a `&T`, a `&mut T`, or the address a `Box<T>` holds — beside the
    /// address of the vtable for the concrete type. `vtable` is the row the
    /// finaliser picked once the concrete type was settled, because a coercion
    /// inside a generic item has no concrete type to name until it is
    /// instantiated.
    MakeDyn { value: Box<TExpr>, trait_def: DefId, vtable: u32 },
    /// A call dispatched through a trait object's vtable. `slot` is the method's
    /// position in the flattened table the resolver numbered, and the receiver's
    /// own second word is the table; nothing here names the concrete type. `sig`
    /// is the signature the call is made at, interned by the finaliser: the table
    /// holds addresses and not the types they are called at.
    DynCall { receiver: Box<TExpr>, trait_def: DefId, slot: u32, sig: u32, args: Vec<TExpr> },
}

/// The vtable row a [`TExprKind::MakeDyn`] carries before the finaliser has
/// settled the concrete type it is for. A value that reaches codegen still
/// holding it is this compiler's own bug, like a `Ty::Param` that did.
pub const NO_VTABLE: u32 = u32::MAX;

/// Where a formatting expression writes.
#[derive(Clone, Debug)]
pub enum TFmtTarget {
    /// A sink the expression owns: `kind` 1 is stdout, 2 stderr and 0 an in-memory
    /// buffer. `panic` flushes the bytes and then exits 101.
    Sink { kind: i64, formatter: Ty, panic: bool },
    /// `&mut Formatter`, already checked.
    Writer(Box<TExpr>),
}

/// One instruction in a formatting expression.
#[derive(Clone, Debug)]
pub enum TFmtPart {
    Lit(String),
    Int { expr: Box<TExpr>, unsigned: bool },
    Bool(Box<TExpr>),
    /// An `f32`/`f64` rendered by the runtime's shortest digits: `debug`
    /// selects the exponent rule and the trailing `.0`.
    Float { expr: Box<TExpr>, debug: bool },
    /// A `&str` (this build's `&[u8]`) rendered as-is.
    Str(Box<TExpr>),
    /// A `&str` rendered quoted and escaped, with `\n`, `\t`, `\\` and `\"`.
    StrDebug(Box<TExpr>),
    /// A `String`, by the bytes of its buffer.
    StringValue { expr: Box<TExpr>, debug: bool },
    /// This build's `String`, by the bytes of its buffer. `StringValue` above is
    /// `core::fmt`'s own sink; this one is the heap string a crate builds, and it
    /// is read through the same two words a `&str` is so `{}` and `{:?}` print
    /// what rustc prints.
    OwnedStr { expr: Box<TExpr>, debug: bool },
    /// `<T as Display|Debug>::fmt(&expr, f)`, the impl the type's own block provides.
    /// `ret` is that method's result type, the discardable `fmt::Result`.
    Call { callee: DefId, inst: Vec<Ty>, expr: Box<TExpr>, ret: Ty },
    /// `<dyn Trait as Display|Debug>::fmt(&expr, f)`: the same call, dispatched
    /// through the object's own table. `slot` is the position `fmt` holds in the
    /// flattened table and `sig` the signature it is called at.
    Dyn { slot: u32, sig: u32, expr: Box<TExpr>, ret: Ty },
    /// `{:?}` on a `Result`: `Ok(..)`/`Err(..)` over the payload's own parts.
    /// MIR branches on the tag and lowers the chosen payload through
    /// `fmt_parts` again, so the payload's Debug shape is written once.
    ResultDbg { expr: Box<TExpr>, ok_ty: Ty, err_ty: Ty },
    /// `{:?}` on an `Option`: `Some(..)`/`None`. Same shape as `ResultDbg`.
    OptionDbg { expr: Box<TExpr>, elem: ElemTy },
    /// `{:?}` on a `Vec`: `[a, b, c]`, each element through Debug.
    VecDbg { expr: Box<TExpr>, elem: ElemTy },
    /// `{:?}` on a raw pointer: `0x` and the address in lowercase hex, which
    /// is rustc's `Ptr` debug shape — the leaf a derived `Debug` over a
    /// `*const T` field writes through.
    Ptr(Box<TExpr>),
}

/// The integer methods this build lowers, named rather than carried as text so a
/// codegen arm and a checker arm cannot drift apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IntMethod {
    WrappingAdd,
    WrappingSub,
    WrappingMul,
    WrappingShl,
    WrappingShr,
    WrappingNeg,
    CheckedAdd,
    CheckedSub,
    CheckedMul,
    CheckedDiv,
    TrailingZeros,
    LeadingZeros,
    Ilog10,
    Abs,
    UnsignedAbs,
    RotateLeft,
    RotateRight,
}

impl IntMethod {
    /// The method this name is, when this build has it.
    pub fn of(name: &str) -> Option<IntMethod> {
        Some(match name {
            "wrapping_add" => IntMethod::WrappingAdd,
            "wrapping_sub" => IntMethod::WrappingSub,
            "wrapping_mul" => IntMethod::WrappingMul,
            "wrapping_shl" => IntMethod::WrappingShl,
            "wrapping_shr" => IntMethod::WrappingShr,
            "wrapping_neg" => IntMethod::WrappingNeg,
            "checked_add" => IntMethod::CheckedAdd,
            "checked_sub" => IntMethod::CheckedSub,
            "checked_mul" => IntMethod::CheckedMul,
            "checked_div" => IntMethod::CheckedDiv,
            "trailing_zeros" => IntMethod::TrailingZeros,
            "ilog10" => IntMethod::Ilog10,
            "abs" => IntMethod::Abs,
            "unsigned_abs" => IntMethod::UnsignedAbs,
            "leading_zeros" => IntMethod::LeadingZeros,
            "rotate_left" => IntMethod::RotateLeft,
            "rotate_right" => IntMethod::RotateRight,
            _ => return None,
        })
    }

    /// Whether it takes an argument, and whether the result is an `Option` rather
    /// than the receiver's own type.
    pub fn arity(self) -> usize {
        match self {
            IntMethod::TrailingZeros
            | IntMethod::LeadingZeros
            | IntMethod::Ilog10
            | IntMethod::Abs
            | IntMethod::UnsignedAbs
            | IntMethod::WrappingNeg => 0,

            _ => 1,
        }
    }

    pub fn checked(self) -> bool {
        matches!(self, IntMethod::CheckedAdd | IntMethod::CheckedSub | IntMethod::CheckedMul | IntMethod::CheckedDiv)
    }
}

/// A float's own methods this build lowers. `to_bits`/`from_bits` are a
/// reinterpretation, `abs` the magnitude; the arithmetic a float method
/// would name (`fract`, `sqrt`, …) is refused by name where it is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FloatMethod {
    ToBits,
    Abs,
}

impl FloatMethod {
    pub fn of(name: &str) -> Option<FloatMethod> {
        Some(match name {
            "to_bits" => FloatMethod::ToBits,
            "abs" => FloatMethod::Abs,
            _ => return None,
        })
    }
}

/// One place a closure's environment is built from: a local of the creating body,
/// and whether the environment holds it or its address.
#[derive(Clone, Debug)]
pub struct ClosureInit {
    pub local: LocalId,
    pub by_ref: bool,
}

/// One checked `match` arm: a pattern whose bindings are already locals, and the
/// body they are visible in.
#[derive(Clone, Debug)]
pub struct TArm {
    pub pattern: TPat,
    pub body: TExpr,
}

#[derive(Clone, Debug)]
pub enum TPat {
    Wild,
    /// The whole scrutinee bound to a local (`x => …`).
    Bind(LocalId),
    Bool(bool),
    /// A literal pattern. The span is carried so a scrutinee that was still an
    /// inference variable at check time can be range-checked once it resolves.
    Int { value: i128, span: Span },
    /// An enum variant or a struct, with the projection each bound field was read
    /// from. `tagged` is whether the shape has more than one variant to tell
    /// apart: a struct and a one-variant enum need no tag test.
    Variant { variant: u32, bindings: Vec<(u32, LocalId, bool)>, tagged: bool },
    /// `[a, b, ..]`: a length test, and the elements it binds by their index from
    /// the start of the slice.
    Slice { test: SliceTest, bindings: Vec<(u64, LocalId)> },
    /// `Some(x)` on an `Option`, which is a tag beside a payload rather than a
    /// variant of an `Adt`: the tag is an `i1` and the payload is member one.
    OptionSome(LocalId),
    /// `Some((a, b))`: the payload local holds the tuple, and each element
    /// local is read out of it by the binding walk — the nested tuple the
    /// iterator patterns (`while let Some((i, c)) = it.next()`) write.
    OptionTuple { payload: LocalId, elements: Vec<LocalId> },
    /// `None`.
    OptionNone,
}

/// What a slice pattern tests before it binds: rustc's length check.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SliceTest {
    /// The type fixes the length (an array's), so every value of that type matches.
    Always,
    /// The length must be exactly this: `[a, b]`.
    Exact(u64),
    /// The length must be at least this: `[a, b, ..]`.
    AtLeast(u64),
}

/// Whether a pattern covers every value of its scrutinee's type, so a `let` may
/// bind it without an `else` clause. A `match` does not ask this: it asks the
/// exhaustive question over all its arms.
pub fn pattern_always(pattern: &TPat) -> bool {
    match pattern {
        TPat::Wild | TPat::Bind(_) => true,
        // A slice pattern's elements are bindings or wilds only, so a length test
        // the type already answers covers everything — and `[..]` matches every
        // slice there is, whatever its length.
        TPat::Slice { test: SliceTest::Always, .. } => true,
        TPat::Slice { test: SliceTest::AtLeast(0), .. } => true,
        // A struct's fields are bindings or wilds — a nested pattern is refused —
        // and the shape has one variant, so it matches every value of its type.
        TPat::Variant { tagged: false, .. } => true,
        _ => false,
    }
}

/// Whether a `let` covers every value of its scrutinee's type, so its clause can
/// never run: the shapes `pattern_always` accepts, and a variant pattern over an
/// enum that has only that variant. The checker and the constant folder both ask
/// this one, so the two cannot disagree about which clauses are reachable.
pub fn covers_every_value(res: &busty_resolve::Resolution, pattern: &TPat, ty: Ty) -> bool {
    if pattern_always(pattern) {
        return true;
    }
    let TPat::Variant { variant, .. } = pattern else { return false };
    let ty = match ty {
        Ty::Ref { def, .. } => Ty::Adt(def),
        Ty::AppRef { app, .. } => Ty::App(app),
        other => other,
    };
    let Some((def, _)) = res.decompose(ty) else { return false };
    let Some(adt) = res.adt(def) else { return false };
    adt.kind == AdtKind::Enum && adt.variants.len() == 1 && *variant == 0
}

/// Lay out a closure's environment: one field per capture, holding either the value
/// or the address of the place it came from.
fn register_environment(
    store: &mut Store,
    res: &mut busty_resolve::Resolution,
    env: DefId,
    name: &str,
    captures: &[Capture],
    span: Span,
) {
    let mut fields = Vec::with_capacity(captures.len());
    for (index, capture) in captures.iter().enumerate() {
        let ty = match capture.by_ref {
            true => Ty::Ptr(store.intern_pointee(capture.ty)),
            false => capture.ty,
        };
        fields.push(busty_store::FieldDef {
            name: Some(index.to_string()),
            ty,
            span,
            vis: busty_store::FieldVis::Public,
        });
    }
    res.set_adt(
        env,
        busty_store::AdtDef {
            name: name.to_owned(),
            kind: AdtKind::Struct,
            variants: vec![busty_store::VariantDef { name: String::new(), fields, tuple: true, named: false }],
        },
    );
}

/// Re-resolve one closure's capture types against the creating body's settled
/// inference, and rewrite its environment when a capture's width changed.
fn refresh_captures(store: &mut Store, res: &mut busty_resolve::Resolution, id: u32, vars: &[VarCell], generic: &[(Option<Ty>, Span)]) {
    let Some(row) = store.closures.get(id as usize).cloned() else { return };
    let mut changed = false;
    let mut captures = row.captures.clone();
    for capture in captures.iter_mut() {
        let resolved = resolve_ty(capture.ty, vars, generic);
        if resolved != capture.ty {
            capture.ty = resolved;
            changed = true;
        }
    }
    if !changed {
        return;
    }
    if let Some(row) = store.closures.get_mut(id as usize) {
        row.captures = captures.clone();
    }
    let name = match store.def_name(row.env) {
        Some(name) => name.to_owned(),
        None => String::new(),
    };
    register_environment(store, res, row.env, &name, &captures, Span::DUMMY);
}

/// The type a capture has once the body's inference is settled: the same rule the
/// finalizer applies to every type in a body, without the spans and lints.
fn resolve_ty(ty: Ty, vars: &[VarCell], generic: &[(Option<Ty>, Span)]) -> Ty {
    match ty {
        Ty::IntVar(index) => match vars.get(index as usize).and_then(|cell| cell.bound) {
            Some(bound) => resolve_ty(bound, vars, generic),
            None => Ty::Int(IntTy::I32),
        },
        Ty::FloatVar(index) => match vars.get(index as usize).and_then(|cell| cell.bound) {
            Some(bound) => resolve_ty(bound, vars, generic),
            None => Ty::Float(busty_store::FloatTy::F64),
        },
        Ty::GenVar(index) => match generic.get(index as usize).and_then(|(bound, _)| *bound) {
            Some(bound) => resolve_ty(bound, vars, generic),
            None => ty,
        },
        other => other,
    }
}

/// Drop a body's first local — a closure's unused environment — and renumber
/// every reference to a later one. A closure that captured nothing has no
/// environment at all, and its shim therefore has one parameter fewer.
fn drop_local_zero(checked: &mut CheckedBody) {
    if checked.locals.is_empty() {
        return;
    }
    checked.locals.remove(0);
    checked.params.retain(|local| *local != 0);
    for local in checked.params.iter_mut() {
        *local -= 1;
    }
    shift_block(&mut checked.block);
}

fn shift_local(local: &mut LocalId) {
    *local -= 1;
}

fn shift_place(place: &mut TPlace) {
    shift_local(&mut place.local);
}

fn shift_block(block: &mut TBlock) {
    for stmt in block.stmts.iter_mut() {
        match stmt {
            TStmt::Let { local, init } => {
                shift_local(local);
                if let Some(init) = init {
                    shift_expr(init);
                }
            }
            TStmt::LetPat { pattern, init, otherwise } => {
                shift_pat(pattern);
                shift_expr(init);
                if let Some(otherwise) = otherwise.as_mut() {
                    shift_expr(otherwise);
                }
            }
            TStmt::Expr(expr) => shift_expr(expr),
        }
    }
    if let Some(tail) = block.tail.as_mut() {
        shift_expr(tail);
    }
}

fn shift_expr(expr: &mut TExpr) {
    match &mut expr.kind {
        TExprKind::Local(local) => shift_local(local),
        TExprKind::Read { place } | TExprKind::Borrow { place, .. } => shift_place(place),
        TExprKind::Assign { place, value } => {
            shift_place(place);
            shift_expr(value);
        }
        TExprKind::ReadField { base, .. } | TExprKind::DerefRead { base, .. } => shift_expr(base),
        TExprKind::Binary(_, left, right) => {
            shift_expr(left);
            shift_expr(right);
        }
        TExprKind::Unary(_, inner) | TExprKind::CoerceFnPtr(inner) | TExprKind::BoxNew(inner) => shift_expr(inner),
        TExprKind::BoxTake { place } => shift_place(place),
        TExprKind::Call { args, .. } => args.iter_mut().for_each(shift_expr),
        TExprKind::CallValue { callee, args } => {
            shift_expr(callee);
            args.iter_mut().for_each(shift_expr);
        }
        TExprKind::Struct { fields, .. } => fields.iter_mut().for_each(shift_expr),
        TExprKind::MethodCall { receiver, args, .. } => {
            shift_expr(receiver);
            args.iter_mut().for_each(shift_expr);
        }
        TExprKind::MakeDyn { value, .. } => shift_expr(value),
        TExprKind::DynCall { receiver, args, .. } => {
            shift_expr(receiver);
            args.iter_mut().for_each(shift_expr);
        }
        TExprKind::Match { scrutinee, arms } => {
            shift_expr(scrutinee);
            for arm in arms.iter_mut() {
                shift_pat(&mut arm.pattern);
                shift_expr(&mut arm.body);
            }
        }
        TExprKind::If { cond, then, otherwise } => {
            shift_expr(cond);
            shift_block(then);
            if let Some(otherwise) = otherwise.as_mut() {
                shift_expr(otherwise);
            }
        }
        TExprKind::While { cond, body } => {
            shift_expr(cond);
            shift_block(body);
        }
        TExprKind::Loop { body } => shift_block(body),
        TExprKind::Block(block) => shift_block(block),
        TExprKind::Return(value) => {
            if let Some(value) = value.as_mut() {
                shift_expr(value);
            }
        }
        TExprKind::Fmt { target, parts } => {
            if let TFmtTarget::Writer(writer) = target {
                shift_expr(writer);
            }
            for part in parts.iter_mut() {
                match part {
                    TFmtPart::Lit(_) => {}
                    TFmtPart::Int { expr, .. }
                    | TFmtPart::Bool(expr)
                    | TFmtPart::Str(expr)
                    | TFmtPart::StrDebug(expr)
                    | TFmtPart::StringValue { expr, .. }
                    | TFmtPart::OwnedStr { expr, .. }
                    | TFmtPart::Dyn { expr, .. }
                    | TFmtPart::Float { expr, .. }
                    | TFmtPart::ResultDbg { expr, .. }
                    | TFmtPart::OptionDbg { expr, .. } | TFmtPart::VecDbg { expr, .. }
                    | TFmtPart::Call { expr, .. } | TFmtPart::Ptr(expr) => shift_expr(expr),
                }
            }
        }
        TExprKind::Intrinsic { receiver, args, .. } => {
            if let Some(receiver) = receiver {
                shift_expr(receiver);
            }
            args.iter_mut().for_each(shift_expr);
        }
        // A panic has no operand a type reaches: its message is static text.
        TExprKind::Panic { .. } => {}
        TExprKind::Str(_) | TExprKind::Unit => {}
        TExprKind::Try { operand, .. } => shift_expr(operand),
        TExprKind::Closure { captures, .. } => {
            for init in captures.iter_mut() {
                shift_local(&mut init.local);
            }
        }
        TExprKind::Array(elements) | TExprKind::Tuple(elements) => elements.iter_mut().for_each(shift_expr),
        TExprKind::Repeat { value, .. } => shift_expr(value),
        TExprKind::Deref(inner) => shift_expr(inner),
        TExprKind::DerefAssign { ptr, value } => {
            shift_expr(ptr);
            shift_expr(value);
        }
        TExprKind::Cast { value, .. } | TExprKind::TempRef { value, .. } => shift_expr(value),
        TExprKind::SliceGet { base, index, .. } | TExprKind::IndexRef { base, index, .. } => {
            shift_place(base);
            shift_expr(index);
        }
        TExprKind::SliceDataPtr { value } => shift_expr(value),
        TExprKind::UnwrapOr { value, default } => {
            shift_expr(value);
            shift_expr(default);
        }
        TExprKind::IntMethod { value, arg, .. } => {
            shift_expr(value);
            if let Some(arg) = arg.as_mut() {
                shift_expr(arg);
            }
        }
        TExprKind::PtrOffset { value, count } => {
            shift_expr(value);
            shift_expr(count);
        }
        TExprKind::PtrCopy { src, dst, count, .. } => {
            shift_expr(src);
            shift_expr(dst);
            shift_expr(count);
        }
        TExprKind::Index { base, index } => {
            shift_place(base);
            shift_expr(index);
        }
        TExprKind::IndexAssign { base, index, value } => {
            shift_place(base);
            shift_expr(index);
            shift_expr(value);
        }
        TExprKind::Len(inner) => shift_expr(inner),
        TExprKind::ForReadDir { iter, body, .. } => {
            shift_expr(iter);
            shift_block(body);
        }
        TExprKind::ForSplit { split, body, .. } => {
            shift_expr(split);
            shift_block(body);
        }
        TExprKind::MakeSlice { place, .. } => shift_place(place),
        TExprKind::SliceRange { base, start, end, .. } => {
            shift_place(base);
            if let Some(start) = start.as_mut() {
                shift_expr(start);
            }
            if let Some(end) = end.as_mut() {
                shift_expr(end);
            }
        }
        TExprKind::ForRange { var, start, end, body, .. } => {
            shift_local(var);
            shift_expr(start);
            shift_expr(end);
            shift_block(body);
        }
        TExprKind::ForSlice { var, slice, body, .. } => {
            shift_local(var);
            shift_expr(slice);
            shift_block(body);
        }
        TExprKind::ForChars { var, string, body } => {
            shift_local(var);
            shift_expr(string);
            shift_block(body);
        }
        TExprKind::StrAsBytes(inner) => shift_expr(inner),
        TExprKind::StringNew => {}
        TExprKind::StringFrom(inner) => shift_expr(inner),
        TExprKind::StringPushStr { base, value } | TExprKind::StringPushChar { base, value } => {
            shift_place(base);
            shift_expr(value);
        }
        TExprKind::StringView { base, .. } => shift_place(base),
        TExprKind::StrViewOf { value, .. } => shift_expr(value),
        TExprKind::StringAdd { value, bytes } => {
            shift_expr(value);
            shift_expr(bytes);
        }
        TExprKind::VecNew { capacity, .. } => {
            if let Some(capacity) = capacity.as_mut() {
                shift_expr(capacity);
            }
        }
        TExprKind::VecLit { items, repeat, .. } => {
            for item in items {
                shift_expr(item);
            }
            if let Some(repeat) = repeat.as_mut() {
                shift_expr(repeat);
            }
        }
        TExprKind::VecPush { base, value } => {
            shift_place(base);
            shift_expr(value);
        }
        TExprKind::Capacity(inner) | TExprKind::VecPop(inner) => shift_expr(inner),
        TExprKind::VecClear(base) => shift_place(base),
        TExprKind::OptionTag { value, .. } => shift_expr(value),
        TExprKind::StrSplit { value, sep } => {
            shift_expr(value);
            shift_expr(sep);
        }
        TExprKind::StrParse { value, .. }
        | TExprKind::TryOption { operand: value }
        | TExprKind::Ok { value }
        | TExprKind::OptionUnwrap { value } => shift_expr(value),
        TExprKind::OptionEq { left, right, .. } => {
            shift_expr(left);
            shift_expr(right);
        }
        TExprKind::ForVec { var, vec, body } => {
            shift_local(var);
            shift_expr(vec);
            shift_block(body);
        }
        TExprKind::MapNew { .. } => {}
        TExprKind::MapInsert { map, key, value, .. } => {
            shift_place(map);
            shift_expr(key);
            shift_expr(value);
        }
        TExprKind::MapGet { map, key, .. } | TExprKind::MapContains { map, key, .. } | TExprKind::MapRemove { map, key, .. } => {
            shift_place(map);
            shift_expr(key);
        }
        TExprKind::MapLen(inner) => shift_expr(inner),
        TExprKind::MapEntryNew { map, key, .. } => {
            shift_place(map);
            shift_expr(key);
        }
        TExprKind::MapOrInsert { entry, value } => {
            shift_expr(entry);
            shift_expr(value);
        }
        TExprKind::MapIter { map, .. } => shift_place(map),
        TExprKind::ForMap { key_var, value_var, map, body } => {
            shift_local(key_var);
            shift_local(value_var);
            shift_expr(map);
            shift_block(body);
        }
        TExprKind::ForBTree { key_var, value_var, map, body } => {
            shift_local(key_var);
            shift_local(value_var);
            shift_expr(map);
            shift_block(body);
        }
        TExprKind::Some(value) => shift_expr(value),
        TExprKind::OptionUnwrapOr { option, default } => {
            shift_expr(option);
            shift_expr(default);
        }
        TExprKind::OptionUnwrapOrElse { option, closure } => {
            shift_expr(option);
            shift_expr(closure);
        }
        TExprKind::OptionFilter { option, predicate } => {
            shift_expr(option);
            shift_expr(predicate);
        }
        TExprKind::OptionMap { option, f } => {
            shift_expr(option);
            shift_expr(f);
        }
        TExprKind::ResultMap { value, f } | TExprKind::ResultMapErr { value, f } => {
            shift_expr(value);
            shift_expr(f);
        }
        TExprKind::OptionAndThen { option, f } => { shift_expr(option); shift_expr(f); }
        TExprKind::OptionOkOr { option, err } => { shift_expr(option); shift_expr(err); }
        TExprKind::ResultAndThen { value, f } | TExprKind::ResultUnwrapOrElse { value, f } => {
            shift_expr(value); shift_expr(f);
        }
        TExprKind::StrTrim(inner) | TExprKind::CowIntoOwned(inner) => shift_expr(inner),
        TExprKind::StrTest { base, pat, .. } => { shift_expr(base); shift_expr(pat); }
        TExprKind::VecExtend { base, other } => { shift_place(base); shift_expr(other); }
        TExprKind::VecSort { base, .. } => shift_place(base),
        TExprKind::StrReplace { base, from, to } => {
            shift_expr(base);
            shift_expr(from);
            shift_expr(to);
        }
        TExprKind::StrToString(inner) | TExprKind::FloatMethod { value: inner, .. } | TExprKind::FloatFromBits { value: inner, .. } => shift_expr(inner),
        TExprKind::CatchUnwind { f, .. } => shift_expr(f),
        TExprKind::BTreeNew { .. } => {}
        TExprKind::BTreeInsert { map, key, value, .. } => {
            shift_place(map);
            shift_expr(key);
            shift_expr(value);
        }
        TExprKind::BTreeGet { map, key, .. } | TExprKind::BTreeContains { map, key, .. } | TExprKind::BTreeRemove { map, key, .. } => {
            shift_place(map);
            shift_expr(key);
        }
        TExprKind::BTreeLen(inner) => shift_expr(inner),
        TExprKind::BTreeEntryNew { map, key, .. } => {
            shift_place(map);
            shift_expr(key);
        }
        TExprKind::BTreeOrInsert { entry, value } => {
            shift_expr(entry);
            shift_expr(value);
        }
        TExprKind::BTreeIter { map, .. } => shift_place(map),
        TExprKind::CowView { value } => shift_expr(value),
        TExprKind::OptionIntoIter { option } => shift_expr(option),
        TExprKind::VecChain { first, second } => {
            shift_expr(first);
            shift_expr(second);
        }
        TExprKind::VecOnce { value } => shift_expr(value),
        TExprKind::VecNext(value) => shift_expr(value),
        TExprKind::Int(_)
        | TExprKind::Float(_)
        | TExprKind::Bool(_)
        | TExprKind::Char(_)
        | TExprKind::Str(_)
        | TExprKind::None { .. }
        | TExprKind::Unit
        | TExprKind::FnItem(_)
        | TExprKind::Break
        | TExprKind::Continue => {}
    }
}

fn shift_pat(pattern: &mut TPat) {
    match pattern {
        TPat::Bind(local) => shift_local(local),
        TPat::Variant { bindings, .. } => {
            for (_, local, _) in bindings.iter_mut() {
                shift_local(local);
            }
        }
        TPat::OptionSome(local) => shift_local(local),
        TPat::OptionTuple { payload, elements } => {
            shift_local(payload);
            for local in elements.iter_mut() {
                shift_local(local);
            }
        }
        TPat::Slice { bindings, .. } => {
            for (_, local) in bindings.iter_mut() {
                shift_local(local);
            }
        }
        TPat::Wild | TPat::OptionNone | TPat::Bool(_) | TPat::Int { .. } => {}
    }
}

/// Whether an expression is a read of a place rather than a value: a local, or a
/// chain of field and deref projections off one. Reading either has no side effect
/// and moves nothing when a wildcard `let` asks for it.
pub fn is_place_read(expr: &TExpr) -> bool {
    // `*b` on a box is a read of the box's pointee, not a value: a wildcard over
    // it leaves the box alone, exactly as it leaves a local alone.
    matches!(expr.kind, TExprKind::Local(_) | TExprKind::Read { .. } | TExprKind::BoxTake { .. })
}

/// Every local a pattern binds.
fn pattern_locals(pattern: &TPat) -> Vec<LocalId> {
    let mut out = Vec::new();
    match pattern {
        TPat::Bind(local) | TPat::OptionSome(local) => out.push(*local),
        TPat::OptionTuple { payload, elements } => {
            out.push(*payload);
            out.extend(elements.iter().copied());
        }
        TPat::Variant { bindings, .. } => out.extend(bindings.iter().map(|(_, local, _)| *local)),
        TPat::Slice { bindings, .. } => out.extend(bindings.iter().map(|(_, local)| *local)),
        TPat::Wild | TPat::OptionNone | TPat::Bool(_) | TPat::Int { .. } => {}
    }
    out
}

/// The `as` conversions this build lowers: every pair of numbers, a number to a
/// pointer, a pointer to a number, and one pointer to another. A cast between two
/// structs, or from a pointer to a `bool`, has no lowering here and is refused by
/// name rather than compiled as a bit-cast of whatever happens to be at the
/// address.
/// Whether core's `From` table converts `src` to `dst` losslessly (the target
/// is x86_64, so `usize`/`isize` are 64-bit): exactly the widenings, nothing
/// that truncates or changes sign semantics.
fn primitive_from(src: busty_store::IntTy, dst: busty_store::IntTy) -> bool {
    use busty_store::IntTy::*;
    src != dst
        && match src {
            U8 => matches!(dst, U16 | U32 | U64 | U128 | Usize | I16 | I32 | I64 | I128 | Isize),
            U16 => matches!(dst, U32 | U64 | U128 | Usize | I32 | I64 | I128 | Isize),
            U32 => matches!(dst, U64 | U128 | Usize | I64 | I128),
            U64 => matches!(dst, U128 | I128),
            U128 => false,
            I8 => matches!(dst, I16 | I32 | I64 | I128 | Isize),
            I16 => matches!(dst, I32 | I64 | I128 | Isize),
            I32 => matches!(dst, I64 | I128),
            I64 => matches!(dst, I128),
            I128 => false,
            Usize => matches!(dst, U128 | I128),
            Isize => matches!(dst, I128),
        }
}

fn castable(from: Ty, to: Ty) -> bool {
    match (from, to) {
        (a, b) if a.is_numeric() && b.is_numeric() => true,
        // rustc takes `bool` to an integer and nowhere else: `true as f64` is
        // E0605 and `p as bool` is E0054.
        (Ty::Bool, Ty::Int(_)) => true,
        // A `char` is a `u32` value with its own type: rustc casts it to every
        // integer, truncating or zero-extending. It is what `ch as usize` in a
        // trie lookup is.
        (Ty::Char, Ty::Int(_)) => true,
        (Ty::Int(_) | Ty::IntVar(_), Ty::RawPtr { .. }) => true,
        (Ty::RawPtr { .. }, Ty::Int(_)) => true,
        (Ty::RawPtr { .. }, Ty::RawPtr { .. }) => true,
        // A reference is an address, but rustc still asks for the pointer to be
        // named first: `&v as usize` is E0606 and `&v as *const T` is not.
        (Ty::PrimRef { .. }, Ty::RawPtr { .. }) => true,
        // A fat pointer cast to another fat pointer (`&[MaybeUninit<u8>] as
        // *const [u8]`): the pair of words does not change, only the element
        // a later dereference would read through it.
        (Ty::Slice { .. }, Ty::Slice { .. }) => true,
        (Ty::Str, Ty::Str) => true,
        // A reference to an array and a pointer to it are one word, and two
        // pointee-carried pointers rename freely between each other.
        (Ty::RefTo { .. }, Ty::Ptr(_)) => true,
        (Ty::Ptr(_), Ty::Ptr(_)) => true,
        (Ty::RefTo { .. }, Ty::RawPtr { .. }) => true,
        _ => false,
    }
}

/// The call-trait bounds an instantiation breaks, as a message and — when the
/// failure is a closure whose own kind is too weak — the kind rustc names with its
/// own code. Shared by the call site that checks a bound against the arguments it
/// settled and by the finalizer that instantiates the callee, because a bound that
/// is not checked at the call is checked nowhere.
fn call_bound_failure(
    store: &mut Store,
    res: &mut Resolution,
    params: &[busty_resolve::GenericParam],
    args: &[Ty],
) -> Option<(Option<CallKind>, String)> {
    for (index, param) in params.iter().enumerate() {
        let Some(bound) = param.call.as_ref() else { continue };
        let Some(arg) = args.get(index).copied() else { continue };
        if !res.is_closed(arg) {
            continue;
        }
        let mut want = FnSig { params: Vec::with_capacity(bound.sig.params.len()), ret: Ty::Unit };
        for ty in &bound.sig.params {
            want.params.push(res.subst_ty(store, *ty, args)?);
        }
        want.ret = res.subst_ty(store, bound.sig.ret, args)?;
        let (kind, have) = match arg {
            Ty::Closure(id) => match store.closures.get(id as usize) {
                Some(row) => (row.kind, row.sig.clone()),
                None => continue,
            },
            Ty::FnPtr(id) => match store.fn_ptrs.get(id as usize) {
                Some(sig) => (CallKind::Fn, sig.clone()),
                None => continue,
            },
            Ty::FnItem(def) => match res.sig(def).cloned() {
                Some(sig) => (CallKind::Fn, sig),
                None => continue,
            },
            _ => {
                let name = ty_text(store, res, arg);
                return Some((
                    None,
                    format!(
                        "the trait bound `{name}: {}(...)` is not satisfied: only a closure, a function pointer or a function item is callable in this build",
                        bound.kind.name()
                    ),
                ));
            }
        };
        let name = ty_text(store, res, arg);
        if !kind.satisfies(bound.kind) {
            return Some((
                Some(bound.kind),
                format!(
                    "expected a closure that implements the `{}` trait, but this closure only implements `{}`",
                    bound.kind.name(),
                    kind.name()
                ),
            ));
        }
        if have != want {
            let mut shown = |sig: &FnSig| {
                let params: Vec<String> = sig.params.iter().map(|ty| ty_text(store, res, *ty)).collect();
                format!("fn({}) -> {}", params.join(", "), ty_text(store, res, sig.ret))
            };
            return Some((
                None,
                format!(
                    "expected a callable with the signature `{}({})`, found `{name}` with `{}`",
                    bound.kind.name(),
                    shown(&want),
                    shown(&have)
                ),
            ));
        }
    }
    None
}

/// How a type reads in a diagnostic, for the code that has no checker around it:
/// a closure is named the way rustc names it, a pointer by its own shape.
fn ty_text(store: &Store, res: &mut Resolution, ty: Ty) -> String {
    match ty {
        Ty::Closure(id) => store
            .closures
            .get(id as usize)
            .map(|row| row.name.clone())
            .unwrap_or_else(|| "{closure}".to_owned()),
        Ty::FnPtr(id) => match store.fn_ptrs.get(id as usize) {
            Some(sig) => {
                let params: Vec<String> = sig.params.iter().map(|ty| ty_text(store, res, *ty)).collect();
                format!("fn({}) -> {}", params.join(", "), ty_text(store, res, sig.ret))
            }
            None => "{function pointer}".to_owned(),
        },
        Ty::FnItem(def) => match store.def_name(def) {
            Some(name) => format!("{{fn {name}}}"),
            None => "{function}".to_owned(),
        },
        Ty::Ptr(id) => match store.pointees.get(id as usize) {
            Some(ty) => format!("&{}", ty_text(store, res, *ty)),
            None => "&{temporary}".to_owned(),
        },
        Ty::Box(id) => match store.pointees.get(id as usize) {
            Some(ty) => format!("Box<{}>", ty_text(store, res, *ty)),
            None => "Box<{struct}>".to_owned(),
        },
        Ty::Tuple(index) => match store.tuple_of(index) {
            Some(elements) => {
                let listed: Vec<String> = elements.iter().map(|element| ty_text(store, res, *element)).collect();
                match elements.len() {
                    1 => format!("({},)", listed[0]),
                    _ => format!("({})", listed.join(", ")),
                }
            }
            None => "{tuple}".to_owned(),
        },
        other => res.ty_name(other),
    }
}

/// What one arm covers, for the exhaustiveness check.
enum Cover {
    All,
    Variant(u32),
    Bool(bool),
}


/// The crate-wide index coherence is checked against. R1–R3 in
/// `docs/typeck-per-item.md`: an impl key per non-blanket impl, one impl list per
/// trait, and the spans E0119 names.
#[derive(Default)]
pub struct CoherenceIndex {
    keys: Vec<(u64, DefId)>,
    by_trait: Vec<(DefId, Vec<DefId>)>,
    spans: Vec<(DefId, Span)>,
}

impl CoherenceIndex {
    /// Register one impl: its key, its trait's list, and the span E0119 names.
    pub fn insert(&mut self, key: u64, impl_def: DefId, trait_def: DefId, span: Span) {
        self.keys.push((key, impl_def));
        match self.by_trait.iter_mut().find(|(t, _)| *t == trait_def) {
            Some((_, list)) => list.push(impl_def),
            None => self.by_trait.push((trait_def, vec![impl_def])),
        }
        self.spans.push((impl_def, span));
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

impl Footprint for CoherenceIndex {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.keys)
            + busty_span::vec_capacity_bytes(&self.by_trait)
            + self.by_trait.iter().map(|(_, v)| busty_span::vec_capacity_bytes(v)).sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.spans)
    }
}

/// One pass, over every impl in the crate. This is the phase that cannot be
/// per-item, and the reason the pipeline has three passes rather than two.
impl CoherenceIndex {
    /// How many impls the index holds.
    pub fn entries(&self) -> usize {
        self.keys.len()
    }
}

pub fn build_coherence(store: &Store, res: &Resolution, _diags: &mut Diags) -> CoherenceIndex {
    let _ = res;
    let mut index = CoherenceIndex::default();
    for (i, impl_row) in store.impls.iter().enumerate() {
        // An inherent impl (`trait_ty` 0) overlaps nothing: its methods live in one
        // namespace per type, which registration already made duplicate-free. The
        // index is the *trait* impl surface, which is what the pass exists to check.
        if impl_row.trait_ty == 0 {
            continue;
        }
        let span = Span::new(impl_row.file, impl_row.span_lo, 0);
        index.insert(i as u64, i as DefId, impl_row.trait_ty, span);
    }
    index
}

/// Whether an `Option` payload of this element type has `==`. A number, a
/// `bool`, a `char` and a `&str` do; a struct or an `Option` of one does not,
/// and is refused by name rather than compared wrongly.
fn comparable_elem(elem: ElemTy) -> bool {
    matches!(elem, ElemTy::Bool | ElemTy::Char | ElemTy::Int(_) | ElemTy::Float(_) | ElemTy::Str)
}

fn refusal(diags: &mut Diags, span: Span, what: &str) {
    diags.error(Code::UNSUPPORTED, span, format!("{what} is not implemented in this build"));
}

/// One primitive type by the name a path writes it: `u8`, `i128`, `f64`, `bool`,
/// `char`. A qualifier naming one is a type a constant may sit on
/// (`u8::MAX_STR_LEN`), and no item declares it.
fn primitive_ty(name: &str) -> Option<Ty> {
    if let Some(int) = busty_store::IntTy::from_name(name) {
        return Some(Ty::Int(int));
    }
    if let Some(float) = busty_store::FloatTy::from_name(name) {
        return Some(Ty::Float(float));
    }
    match name {
        "bool" => Some(Ty::Bool),
        "char" => Some(Ty::Char),
        _ => None,
    }
}

/// One inference variable: an unsuffixed integer or float literal whose type is
/// still open, or a `let` binding that inherited such a variable.
#[derive(Clone, Copy, Debug)]
struct VarCell {
    bound: Option<Ty>,
}

struct LoopInfo {
    broken: bool,
    /// The move flags on every path that leaves through `break`, OR'd together:
    /// a `break` continues at the code after the loop, so a value it moved is
    /// still moved there — unlike a `return`, whose moves leave with the frame.
    break_flags: Option<Vec<bool>>,
    /// The initialization state on every path that leaves through `break`,
    /// AND'd together: a binding initialized on the way out of one `break` and
    /// not another's is not initialized after the loop.
    break_inits: Option<Vec<bool>>,
}

/// What a parameter is called, so a body can name it. Registration carries types
/// and lowering carries the body; the names come from the source between them.
#[derive(Clone, Debug)]
pub struct ParamName {
    pub name: String,
    pub mutable: bool,
    pub span: Span,
}

/// Whether `T::default()` and a zeroed `T` are the same value: the types whose
/// empty value is all bits zero. `core::mem::take` writes the empty value, so this
/// is the set of pointees it can be called on and still agree with rustc.
fn zero_is_default(ty: Ty) -> bool {
    match ty {
        Ty::Bool | Ty::Char | Ty::Int(_) | Ty::Float(_) => true,
        Ty::Array { elem, .. } => zero_is_default(elem.ty()),
        _ => false,
    }
}

struct Checker<'a> {
    store: &'a mut Store,
    res: &'a mut Resolution,
    diags: &'a mut Diags,
    /// The module the body was written in: every bare name and every path it
    /// reads resolves from here, and it is the reader whose visibility the
    /// privacy checks are made against.
    module: ModuleId,
    owner_name: String,
    ret: Ty,
    /// The instantiation the body is checked under: the arguments of the clone
    /// whose def this body belongs to, empty for a non-generic item. Every
    /// [`Ty::Param`] a signature or an annotation names is read through it.
    subst: Vec<Ty>,
    /// `Self`'s type for a method body, which is what `Self::K` and `Self { … }`
    /// resolve against. `None` in a free function.
    self_ty: Option<Ty>,
    /// The clone def whose body this is, which is what names its parameters.
    owner: DefId,
    /// The synthesised prelude files: `core`'s floor and the `std` surface. A name
    /// in one of them is the standard library's, which is what tells a rule about
    /// `core::mem::take` apart from a crate's own function of that name.
    prelude: Vec<busty_span::FileId>,
    /// The trait whose `impl` this body was written in, when it was: `Self::Item`
    /// is that trait's associated type, and two traits declaring the same name must
    /// not make the enclosing block's own body ambiguous.
    owner_trait: Option<DefId>,
    /// Whose generic parameters a written type resolves against: this body's own
    /// item, or — for a closure body — the item the closure was written in. A shim
    /// has no parameters of its own, and `let y: T = t;` inside a closure written in
    /// `fn go<T>(t: T)` names `T` one scope out.
    param_owner: DefId,
    /// A closure's parameter types as its source wrote them, `Ty::Param` and all,
    /// where the checked signature has the instantiation substituted in. A call
    /// through such a parameter is decided by the bound the name carries.
    written_params: Vec<Option<Ty>>,
    /// The generic arguments a call site left open, and the span that site is at.
    /// A body finalised with one of these still unbound is rustc's E0282: there is
    /// no fallback for a type parameter, and guessing one would compile a program
    /// rustc refuses.
    generic: Vec<(Option<Ty>, Span)>,
    vars: Vec<VarCell>,
    locals: Vec<LocalDecl>,
    /// Whether a borrow of a literal (`&0`) is admitted here. rustc gives a
    /// temporary its statement's life; this build has no lifetime, so the slot the
    /// literal is materialised in exists only as a call argument — the one place a
    /// reference cannot outlive it (`unwrap_or(&0)`). Everywhere else the borrow of
    /// a temporary is refused by name, as it always was.
    temp_ref_ok: bool,
    /// How many `unsafe` blocks this body is nested in. Inside one, a raw-pointer
    /// read or write and a call to an `unsafe` method are admitted; outside, they
    /// are rustc's E0133. The block is a scope and nothing else: it changes what
    /// this check polices, not what the body lowers to.
    unsafe_depth: usize,
    /// The block nesting depth: 0 is the body itself, every nested block one more.
    /// The ids of the scopes open right now, outermost first. A binding is
    /// visible when its scope is one of these.
    scopes: Vec<usize>,
    /// The next unused scope id. Ids are unique for the whole function, which is
    /// what a sibling block needs: equal depth is not one scope.
    next_scope: usize,
    loops: Vec<LoopInfo>,
    /// The vectors a live `for` loop is reading through a slice of their buffer,
    /// by place: a vector in a local and one reached through a field are the same
    /// borrow, and writing either moves the buffer under the loop. rustc refuses
    /// that with E0502, and this build has no borrow checker to reach the same
    /// answer any other way.
    frozen: Vec<TPlace>,
    /// The locals a live `for` loop borrows *part* of. A method call on one of
    /// them takes `&mut` of the whole value — the call does not say which field it
    /// writes — so it is refused where a direct write to a sibling field is not,
    /// which is the granularity rustc's borrow checker reaches too.
    frozen_roots: Vec<LocalId>,
    /// Set when this body is a closure's. Its captures are places inside the
    /// environment, and a name that is not a local of this body is one of them.
    closure: Option<ClosureBody>,
    /// When this body is a closure's, the closures written inside it, whose bodies
    /// are handed back with this body's check.
    inner_closures: Vec<PendingClosure>,
    /// Whether a refusal has already been reported for this expression, so the
    /// name-not-found error that would follow it is not printed as a second cause.
    suppressed: bool,
    /// Every closure this body created, so their capture types can be resolved once
    /// the body's own inference has settled. A capture taken before its variable's
    /// type was known would otherwise lay its environment field out at the wrong
    /// width.
    created_closures: Vec<u32>,
    /// While set, a whole-value read does not move what it reads. A call through a
    /// `Fn`/`FnMut` closure borrows the closure, and reading it as a value first
    /// would have consumed it.
    no_move: bool,
    /// The constants whose initialisers are being expanded right now: a constant
    /// that names itself is a dependency cycle, refused by name rather than
    /// expanded forever.
    expanding_consts: Vec<DefId>,
    /// The same for an associated constant, which has no def of its own: the type it
    /// is read through, the trait a qualified path fixed, and its name.
    expanding_assoc_consts: Vec<(Ty, Option<DefId>, String)>,
    /// Each module-level constant this body reads, and the local that holds its
    /// value: a constant is a value with a place, so `TABLE[1]` indexes it.
    const_locals: Vec<(DefId, LocalId)>,
    /// The `let` statements that initialise those locals. They are prepended to
    /// the body's outermost block, in dependency order, before its own code.
    preset: Vec<TStmt>,
    /// Whether a constant's dependency cycle has already been reported, so the
    /// second visit to the same cycle is silent rather than a second error.
    const_cycle: bool,
    /// The constants whose initialiser was already refused, so a read of one does
    /// not report the same error a second time.
    failed_consts: Vec<DefId>,
    /// While set, the expression being checked is a constant's initialiser: it
    /// runs at compile time, so no binding of the body that reads the constant is
    /// in its scope.
    in_const: bool,
    /// The constants a body names by a qualified path (`tables::TABLE`), with the
    /// local that holds each value: a qualified constant is a place too, so
    /// `tables::TABLE[i]` indexes it.
    qualified_consts: Vec<(Vec<String>, LocalId)>,
    /// The `use` declarations written in blocks this body is checking, innermost
    /// block last. rustc hoists a block's `use` to the whole block, so they are
    /// resolved when the block opens and consulted before the module's names.
    use_scopes: Vec<BlockUse>,
}

/// The names one block's `use` declarations brought into scope.
#[derive(Clone, Default)]
struct BlockUse {
    /// The scope the block opened, so a name is only visible while it is open.
    scope: usize,
    values: Vec<(String, DefId)>,
    types: Vec<(String, DefId)>,
    modules: Vec<(String, ModuleId)>,
    /// The enum and variant index an enum glob brought in under a bare name.
    variants: Vec<(String, DefId, u32)>,
    /// Names two globs in this block landed on with different targets: rustc's
    /// E0659, reported where the name is used.
    ambiguous: Vec<(String, Namespace)>,
}

/// What a block's `use` bound one name to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockTarget {
    Module(ModuleId),
    Def(DefId),
    Variant(DefId, u32),
}

/// Bind one name in one block scope, or note that two globs disagree about it. A
/// name already bound to the same target changes nothing; a name bound to another
/// target becomes rustc's ambiguity rather than the first binding winning.
fn place_block(out: &mut BlockUse, name: &str, ns: Namespace, target: BlockTarget) {
    let bound: Vec<BlockTarget> = match ns {
        Namespace::Type => out
            .modules
            .iter()
            .filter(|(seen, _)| seen == name)
            .map(|(_, module)| BlockTarget::Module(*module))
            .chain(out.types.iter().filter(|(seen, _)| seen == name).map(|(_, def)| BlockTarget::Def(*def)))
            .collect(),
        Namespace::Value => out
            .values
            .iter()
            .filter(|(seen, _)| seen == name)
            .map(|(_, def)| BlockTarget::Def(*def))
            .chain(
                out.variants
                    .iter()
                    .filter(|(seen, _, _)| seen == name)
                    .map(|(_, def, index)| BlockTarget::Variant(*def, *index)),
            )
            .collect(),
    };
    if bound.contains(&target) {
        return;
    }
    if !bound.is_empty() {
        if !out.ambiguous.iter().any(|(seen, at)| seen == name && *at == ns) {
            out.ambiguous.push((name.to_owned(), ns));
        }
        return;
    }
    match (ns, target) {
        (Namespace::Type, BlockTarget::Module(module)) => out.modules.push((name.to_owned(), module)),
        (Namespace::Type, BlockTarget::Def(def)) => out.types.push((name.to_owned(), def)),
        (Namespace::Value, BlockTarget::Def(def)) => out.values.push((name.to_owned(), def)),
        (Namespace::Value, BlockTarget::Variant(def, index)) => out.variants.push((name.to_owned(), def, index)),
        _ => {}
    }
}

/// Check one module-level constant's initialiser on its own. rustc checks every
/// item whether or not anything reads it, so a constant whose value is not a
/// constant expression, or is of the wrong type, is an error even in a crate that
/// never uses it.
pub fn check_item_const(
    store: &mut Store,
    res: &mut Resolution,
    def: DefId,
    diags: &mut Diags,
) -> bool {
    let Some(item) = res.value_item(def) else { return true };
    let (name, module, ty, span) = (item.name.clone(), item.module, item.ty, item.span);
    let mut checker = Checker::new(store, res, diags, module, def, name.clone(), ty, Vec::new(), None, Vec::new());
    checker.preset_const(&name, 0, span);
    !checker.diags.has_errors()
}

/// What a closure body's checker needs that an ordinary body's does not: the
/// environment it reads captures through, the enclosing body's locals it may
/// capture, and what the body has done to the captures so far.
struct ClosureBody {
    /// The row in [`Store::closures`].
    id: u32,
    /// The environment's def, and the local that holds its address.
    env: DefId,
    env_local: LocalId,
    /// The enclosing body's locals, as the closure sees them: a name it does not
    /// declare is captured from here.
    outer: Vec<OuterLocal>,
    /// Every capture, in environment-field order.
    captures: Vec<Capture>,
    /// The call trait the body's uses force: reading is `Fn`, writing is `FnMut`,
    /// moving out is `FnOnce`.
    kind: CallKind,
    /// Whether the closure was written `move`.
    by_move: bool,
    /// Whether this closure was written inside another closure's body.
    nested: bool,
    /// The locals of this body that name a capture, with the projection it is read
    /// through.
    accesses: Vec<(LocalId, CaptureAccess)>,
    /// The enclosing body's local each capture came from, in field order: what the
    /// creating body builds the environment out of.
    sources: Vec<LocalId>,
}

/// A local of the enclosing body that a closure can capture.
struct OuterLocal {
    local: LocalId,
    name: String,
    ty: Ty,
    mutable: bool,
    /// Whether the binding held a value where the closure was written. A capture
    /// of one that did not is E0381 at the capture.
    init: bool,
}

/// A closure body waiting for its creator's inference to settle: the body, and the
/// variable space the body's types are written in.
struct PendingClosure {
    body: CheckedBody,
    vars: Vec<VarCell>,
    generic: Vec<(Option<Ty>, Span)>,
}

/// Where one capture lives in the environment.
#[derive(Clone, Copy)]
struct CaptureAccess {
    field: u32,
    by_ref: bool,
}

/// Check one body against the complete registration. Returns `None` when the body
/// is not checkable, with a coded diagnostic: a deferral is an error, never an
/// acceptance.
pub fn check_body(
    store: &mut Store,
    res: &mut Resolution,
    ast: &BodyTree,
    params: &[ParamName],
    body: BodyId,
    subst: &[Ty],
    self_ty: Option<Ty>,
    diags: &mut Diags,
    lints: busty_diag::Lints,
    refused_consts: &[DefId],
    prelude: &[busty_span::FileId],
) -> Option<CheckedBody> {
    let row = store.bodies.get(body as usize)?.clone();
    let def = store.defs.get(row.owner as usize)?.clone();
    let item_span = Span::new(def.file, def.span_lo, 0);
    let owner_name = store.def_name(row.owner).unwrap_or("this function").to_owned();

    // Every one of these is carried from the source and refused rather than
    // dropped: an attribute decides which items exist and a qualifier decides what
    // calling the function means, so discarding either compiles a program rustc
    // rejects.
    for (bit, what) in [
        (def_sig::ABI, "an `extern` function"),
        // `const fn` is accepted: the body is checked and compiled like any other
        // function's, so a call outside a constant is a real call. What `const`
        // promises is that the same body can be evaluated where a constant is
        // needed, and that evaluation is the const layer's job, not this check's.
        (def_sig::ASYNC, "an `async fn`"),
    ] {
        if def.sig & bit != 0 {
            refusal(diags, item_span, what);
            return None;
        }
    }
    // A template's signature is checked under the instantiation this body is the
    // clone of: every parameter becomes its argument, and every type that names a
    // generic struct becomes the instantiation the caller asked for.
    let Some(template_sig) = res.sig(row.owner).cloned() else {
        diags.error(
            Code::NOT_BUILT,
            item_span,
            format!("`{owner_name}` has no registered signature: registration and lowering disagree"),
        );
        return None;
    };
    let mut sig = FnSig { params: Vec::with_capacity(template_sig.params.len()), ret: template_sig.ret };
    for param in &template_sig.params {
        match res.subst_ty(store, *param, subst) {
            Some(ty) => sig.params.push(ty),
            None => {
                diags.error(
                    Code::NOT_BUILT,
                    item_span,
                    format!("the instantiation of `{owner_name}` could not be built: its signature names a type parameter with no argument"),
                );
                return None;
            }
        }
    }
    match res.subst_ty(store, template_sig.ret, subst) {
        Some(ty) => sig.ret = ty,
        None => {
            diags.error(
                Code::NOT_BUILT,
                item_span,
                format!("the instantiation of `{owner_name}` could not be built: its return type names a type parameter with no argument"),
            );
            return None;
        }
    }

    // `main`'s shape is rustc's, with rustc's codes: parameters are E0580 and a
    // return type that is not `()` is E0277.
    if res.main == Some(row.owner) {
        if !sig.params.is_empty() {
            diags.error(
                Code::MAIN_WRONG_TYPE,
                item_span,
                "`main` function has wrong type: `main` is not allowed to have parameters",
            );
            return None;
        }
        if sig.ret != Ty::Unit {
            diags.error(
                Code::INVALID_MAIN_RETURN,
                item_span,
                format!("`main` has invalid return type `{}`: `main` can only return `()` in this build", res.ty_name(sig.ret)),
            );
            return None;
        }
    }

    let module = res.module_of(row.owner);
    let mut checker = Checker::new(store, res, diags, module, row.owner, owner_name, sig.ret, subst.to_vec(), self_ty, prelude.to_vec());
    // An `unsafe fn`'s body is an unsafe context of its own, as rustc reads
    // it: the operations an `unsafe` block admits need no block inside.
    if def.sig & def_sig::UNSAFE != 0 {
        checker.unsafe_depth = 1;
    }
    // A constant the item pass refused is already reported: reading it here is
    // the same error, so it stays silent.
    checker.failed_consts.extend_from_slice(refused_consts);
    let params = checker.declare_params(&sig, params);
    // A module-level constant is a value with a place: its initialiser is checked
    // once, in the constant's own module, into a local this body reads. The locals
    // are declared in the body's own scope and their initialisers run before its
    // first statement, in dependency order.
    // The constants' locals go in the body's outer scope, which is already open,
    // so one constant's initialiser can read another's place.
    let body_scope = 0;
    let mut named = Vec::new();
    collect_path_names(ast, &mut named);
    named.sort();
    named.dedup();
    for name in named {
        match name.split_once("::") {
            Some(_) => {
                let segments: Vec<String> = name.split("::").map(str::to_owned).collect();
                checker.preset_qualified_const(&segments, body_scope, item_span);
            }
            None => checker.preset_const(&name, body_scope, item_span),
        }
    }
    let block = match checker.check_block(ast, Some(sig.ret), item_span) {
        Ok(block) => block,
        Err(()) => return None,
    };
    if checker.diags.has_errors() {
        return None;
    }
    let created = std::mem::take(&mut checker.created_closures);
    let mut pending = std::mem::take(&mut checker.inner_closures);
    let vars = checker.vars.clone();
    let generic = std::mem::take(&mut checker.generic);
    let mut checked = CheckedBody {
        closure: None,
        generic: Vec::new(),
        owner: row.owner,
        body,
        ty: block.ty,
        sig,
        locals: std::mem::take(&mut checker.locals),
        params,
        block,
        closures: Vec::new(),
    };
    // Everything downstream of here reads concrete types: the inference variables
    // are resolved (with rustc's `i32`/`f64` fallback), every literal is checked
    // against the type it landed in, and each `println!`'s `printf` format is built.
    drop(checker);
    // The body's inference has settled: a capture whose variable was still open
    // when the closure was built is laid out now, at the width it actually has.
    for id in created {
        refresh_captures(store, res, id, &vars, &generic);
    }
    // A closure body was finalised before its creator finished, so a capture it read
    // as an open variable is finalised again against what the creator settled. The
    // creator's variable space is the prefix of the closure's, which is what makes
    // the closure's indices readable in it.
    for closure in pending.iter_mut() {
        let mut merged = vars.clone();
        while merged.len() < closure.vars.len() {
            match closure.vars.get(merged.len()) {
                Some(cell) => merged.push(cell.clone()),
                None => break,
            }
        }
        if !finalize_closure_body(&mut closure.body, &merged, &generic, store, res, diags, lints) {
            return None;
        }
    }
    checked.closures = pending.into_iter().map(|closure| closure.body).collect();
    if !finalize_body(&mut checked, &vars, &generic, store, res, diags, lints) {
        return None;
    }
    Some(checked)
}

/// A closure body and the bodies written inside it, finalised against the creating
/// body's settled inference. A closure in a closure is a body of its own one level
/// down, and its types are written in the same variable space as its grandparent's:
/// leaving it unfinalised is what left an inner shim returning the fallback width
/// while its call site had already been pinned to `i64`.
fn finalize_closure_body(
    body: &mut CheckedBody,
    vars: &[VarCell],
    generic: &[(Option<Ty>, Span)],
    store: &mut Store,
    res: &mut Resolution,
    diags: &mut Diags,
    lints: busty_diag::Lints,
) -> bool {
    // This body's own generic space: its creating body's answers for the indices it
    // inherited, and its own for the ones it opened. An inner body's argument is not
    // its parent's argument, even where the two share an index.
    let mut merged = generic.to_vec();
    while merged.len() < body.generic.len() {
        merged.push(body.generic[merged.len()]);
    }
    if !finalize_body(body, vars, &merged, store, res, diags, lints) {
        return false;
    }
    // The shim's signature is the one the body settled: a return type nothing
    // declared is the tail's, resolved against the creator's inference. The
    // registered copy is refreshed with it, env parameter and all, because that is
    // what a bound reads when the closure is passed as an argument — it was
    // registered before the tail had a type.
    if let Some(id) = body.closure {
        let settled = store.closures.get(id as usize).map(|row| (row.shim, row.env, row.captures.is_empty()));
        if let Some(row) = store.closures.get_mut(id as usize) {
            row.sig = body.sig.clone();
        }
        if let Some((shim, env, no_captures)) = settled {
            let mut sig = body.sig.clone();
            if !no_captures {
                sig.params.insert(0, Ty::Ptr(store.intern_pointee(Ty::Adt(env))));
            }
            if let Some(entry) = res.sigs.get_mut(shim) {
                *entry = sig;
            }
        }
    }
    for inner in body.closures.iter_mut() {
        if !finalize_closure_body(inner, vars, &merged, store, res, diags, lints) {
            return false;
        }
    }
    true
}

/// What a method lookup found: the one that applies, several that could, or none.
enum Lookup {
    Found(busty_resolve::Method, Vec<Ty>),
    /// Several candidates, and whether the written arguments cannot tell them
    /// apart (`true`): rustc's E0283 when nothing can settle the self type, E0034
    /// when items differ but the name resolves to more than one.
    Ambiguous(bool),
    Missing,
}

/// One side of a comparison: a place, borrowed rather than read, or a value that
/// was already checked and goes in a temporary of its own.
#[derive(Clone, Debug)]
pub enum ComparisonOperand {
    Place(TPlace, Ty),
    Value(TExpr, Ty),
}

impl ComparisonOperand {
    fn ty(&self) -> Ty {
        match self {
            ComparisonOperand::Place(_, ty) | ComparisonOperand::Value(_, ty) => *ty,
        }
    }

    /// The operand as the value of its own type, which is what the `&str` leaf
    /// takes.
    fn value(self, wanted: Ty, span: Span) -> TExpr {
        match self {
            ComparisonOperand::Place(place, _) => TExpr { ty: wanted, span, kind: TExprKind::Read { place } },
            ComparisonOperand::Value(expr, _) => expr,
        }
    }

    /// The operand as the reference the impl's method takes.
    fn reference(self, borrowed: Ty, span: Span) -> TExpr {
        match self {
            ComparisonOperand::Place(place, ty) if ty == borrowed => {
                TExpr { ty: borrowed, span, kind: TExprKind::Read { place } }
            }
            ComparisonOperand::Place(place, _) => {
                TExpr { ty: borrowed, span, kind: TExprKind::Borrow { place, mutable: false } }
            }
            ComparisonOperand::Value(expr, ty) if ty == borrowed => expr,
            ComparisonOperand::Value(expr, _) => {
                TExpr { ty: borrowed, span, kind: TExprKind::TempRef { value: Box::new(expr), mutable: false } }
            }
        }
    }
}

impl<'a> Checker<'a> {
    /// A checker for one item's code, with no locals yet: a function's body
    /// declares its parameters next, a constant's initialiser declares none.
    fn new(
        store: &'a mut Store,
        res: &'a mut Resolution,
        diags: &'a mut Diags,
        module: ModuleId,
        owner: DefId,
        owner_name: String,
        ret: Ty,
        subst: Vec<Ty>,
        self_ty: Option<Ty>,
        prelude: Vec<busty_span::FileId>,
    ) -> Self {
        let owner_trait = res.methods.iter().find(|method| method.def == owner).and_then(|method| method.trait_def);
        Checker {
            store,
            res,
            diags,
            module,
            owner_name,
            ret,
            subst,
            self_ty,
            owner,
            owner_trait,
            param_owner: owner,
            prelude,
            written_params: Vec::new(),
            generic: Vec::new(),
            vars: Vec::new(),
            locals: Vec::new(),
            // The item's own scope, open for the whole of it.
            scopes: vec![0],
            next_scope: 1,
            loops: Vec::new(),
            frozen: Vec::new(),
            frozen_roots: Vec::new(),
            closure: None,
            inner_closures: Vec::new(),
            suppressed: false,
            no_move: false,
            created_closures: Vec::new(),
            expanding_consts: Vec::new(),
            expanding_assoc_consts: Vec::new(),
            const_locals: Vec::new(),
            preset: Vec::new(),
            unsafe_depth: 0,
            temp_ref_ok: false,
            const_cycle: false,
            failed_consts: Vec::new(),
            in_const: false,
            qualified_consts: Vec::new(),
            use_scopes: Vec::new(),
        }
    }

    /// The item a bare value name names in this body: a block's own `use` first,
    /// then the body's module.
    fn lookup_value(&self, name: &str) -> Option<DefId> {
        match self.block_value(name) {
            Some(def) => def,
            None => self.res.lookup_value(self.store, self.module, name),
        }
    }

    /// The item a bare type name names in this body: a block's own `use` first,
    /// then the body's module.
    fn lookup_type(&self, name: &str) -> Option<DefId> {
        match self.block_type(name) {
            Some(def) => def,
            None => self.res.lookup_type(self.store, self.module, name),
        }
    }

    /// What the innermost open block's `use` declarations say `name` is, in the
    /// value namespace: `Some(None)` when one of them shadows the module's name
    /// without naming an item — an ambiguous glob — and `None` when no open block
    /// has anything to say about it.
    fn block_value(&self, name: &str) -> Option<Option<DefId>> {
        self.block_name(name, Namespace::Value)
    }

    fn block_type(&self, name: &str) -> Option<Option<DefId>> {
        self.block_name(name, Namespace::Type)
    }

    fn block_name(&self, name: &str, ns: Namespace) -> Option<Option<DefId>> {
        self.block_name_scope(name, ns).map(|(_, def)| def)
    }

    /// The same, with the scope id the answer came from: an import written in a
    /// block nested inside a binding's own block shadows that binding.
    fn block_name_scope(&self, name: &str, ns: Namespace) -> Option<(usize, Option<DefId>)> {
        for use_scope in self.use_scopes.iter().rev() {
            if !self.scopes.contains(&use_scope.scope) {
                continue;
            }
            if use_scope.ambiguous.iter().any(|(seen, namespace)| seen == name && *namespace == ns) {
                return Some((use_scope.scope, None));
            }
            let table = match ns {
                Namespace::Type => &use_scope.types,
                Namespace::Value => &use_scope.values,
            };
            if let Some(def) = table.iter().rev().find(|(seen, _)| seen == name).map(|(_, def)| *def) {
                return Some((use_scope.scope, Some(def)));
            }
        }
        None
    }



    /// The module an open block's `use` brought in under `name`, if one did.
    /// `Some(None)` is a name the block shadowed without binding.
    fn block_module(&self, name: &str) -> Option<Option<ModuleId>> {
        for use_scope in self.use_scopes.iter().rev() {
            if !self.scopes.contains(&use_scope.scope) {
                continue;
            }
            if use_scope.ambiguous.iter().any(|(seen, ns)| seen == name && *ns == Namespace::Type) {
                return Some(None);
            }
            if let Some(module) = use_scope.modules.iter().rev().find(|(seen, _)| seen == name).map(|(_, module)| *module) {
                return Some(Some(module));
            }
        }
        None
    }

    /// The enum and variant index a glob brought into this body's scope under a
    /// bare name: an open block's own glob first, then the module's.
    fn glob_variant_of(&self, name: &str) -> Option<(DefId, u32)> {
        if self.is_ambiguous(name, Namespace::Value) || self.is_ambiguous(name, Namespace::Type) {
            return None;
        }
        for use_scope in self.use_scopes.iter().rev() {
            if !self.scopes.contains(&use_scope.scope) {
                continue;
            }
            if let Some((def, index)) =
                use_scope.variants.iter().rev().find(|(seen, _, _)| seen == name).map(|(_, def, index)| (*def, *index))
            {
                return Some((def, index));
            }
        }
        self.res.glob_variant(self.module, name)
    }

    /// Whether `name` is one two globs landed on with different targets.
    ///
    /// An open block's own `use` settles the question first: an import written in
    /// an inner block shadows the module's name whether the module's is ambiguous
    /// or not.
    fn is_ambiguous(&self, name: &str, ns: Namespace) -> bool {
        match self.block_name_scope(name, ns) {
            Some((_, def)) => def.is_none(),
            None => self.res.ambiguous_name(self.module, name, ns),
        }
    }

    /// Whether `name` is one two globs landed on with different targets, in which
    /// case using it is rustc's E0659. Reports the error and returns `true`.
    fn ambiguous_name(&mut self, name: &str, ns: Namespace, span: Span) -> bool {
        if !self.is_ambiguous(name, ns) {
            return false;
        }
        self.diags.error(Code::AMBIGUOUS_GLOB, span, format!("`{name}` is ambiguous"));
        true
    }

    /// The names one block's `use` declarations bring into scope, resolved where
    /// the block opens. A leaf that does not resolve is rustc's `E0432` (or the
    /// code the resolver gave it) at its own span.
    fn block_uses(&mut self, block: &BodyTree, scope: usize) -> BlockUse {
        let mut out = BlockUse { scope, ..BlockUse::default() };
        let mut explicit: Vec<(String, Namespace)> = Vec::new();
        let mut globs: Vec<&busty_syntax::UseLeaf> = Vec::new();
        for stmt in &block.stmts {
            let StmtForm::Use(leaves) = &stmt.form else { continue };
            for leaf in leaves {
                match leaf.glob {
                    // An explicit `use` wins over a glob wherever the two are
                    // written in one block, so the globs are placed after them.
                    true => globs.push(leaf),
                    false => self.block_use_leaf(leaf, &mut out, &mut explicit),
                }
            }
        }
        for leaf in globs {
            self.block_glob_leaf(leaf, &mut out);
        }
        out
    }

    /// One named `use` inside a block: bind every item and module the path names
    /// under the name the leaf gives it, in the namespaces the items occupy.
    fn block_use_leaf(
        &mut self,
        leaf: &busty_syntax::UseLeaf,
        out: &mut BlockUse,
        explicit: &mut Vec<(String, Namespace)>,
    ) {
        let leaf = leaf.clone();
        let target = match busty_resolve::resolve_leaf(self.res, self.store, self.module, &Vis::Private, &leaf) {
            Ok(target) => target,
            Err(error) => {
                self.diags.error(error.code, leaf.span, error.message);
                return;
            }
        };
        let (target, name) = target;
        let mut put = |checker: &mut Self, ns: Namespace, target: BlockTarget| {
            if explicit.iter().any(|(seen, at)| *at == ns && *seen == name) {
                checker.diags.error(
                    Code::DUPLICATE_IMPORT,
                    leaf.span,
                    format!("the name `{name}` is defined multiple times"),
                );
                return;
            }
            explicit.push((name.clone(), ns));
            place_block(out, &name, ns, target);
        };
        if let Some(module) = target.module {
            put(self, Namespace::Type, BlockTarget::Module(module));
        }
        for def in target.defs {
            for ns in self.block_namespaces(def) {
                put(self, ns, BlockTarget::Def(def));
            }
        }
    }

    /// One glob inside a block: bring every name it reaches into the block's scope.
    fn block_glob_leaf(&mut self, leaf: &busty_syntax::UseLeaf, out: &mut BlockUse) {
        let source = match busty_resolve::glob_source(self.res, self.store, self.module, leaf) {
            Ok(source) => source,
            Err(error) => {
                self.diags.error(error.code, leaf.span, error.message);
                return;
            }
        };
        for entry in busty_resolve::glob_entries(self.res, self.store, source, self.module) {
            if let Some(module) = entry.module {
                place_block(out, &entry.name, Namespace::Type, BlockTarget::Module(module));
            }
            if let Some((def, index)) = entry.variant {
                place_block(out, &entry.name, Namespace::Value, BlockTarget::Variant(def, index));
            }
            for def in &entry.defs {
                for ns in self.block_namespaces(*def) {
                    place_block(out, &entry.name, ns, BlockTarget::Def(*def));
                }
            }
        }
    }

    /// The namespaces an item occupies, as a block's `use` binds it: a `struct` is
    /// a type (and a unit struct a value), a `fn` and a module-level `const` are
    /// values, an `enum` and a `trait` are types.
    fn block_namespaces(&self, def: DefId) -> Vec<Namespace> {
        let mut out: Vec<Namespace> = Vec::new();
        if self.res.sig(def).is_some() || self.res.value_item(def).is_some() {
            out.push(Namespace::Value);
        }
        if self.res.adt(def).is_some() || self.res.trait_of(def).is_some() {
            out.push(Namespace::Type);
        }
        if let Some(adt) = self.res.adt(def) {
            let unit = adt.kind == AdtKind::Struct
                && adt
                    .variants
                    .first()
                    .is_some_and(|variant| variant.fields.is_empty() && !variant.tuple && !variant.named);
            if unit && !out.contains(&Namespace::Value) {
                out.push(Namespace::Value);
            }
        }
        out
    }

    /// Where a path starts: a block's own `use` may bring a module in, and a path
    /// written inside that block names it as its first segment.
    fn path_root<'s>(&self, segments: &'s [String]) -> (ModuleId, &'s [String]) {
        if segments.len() > 1 {
            if let Some(Some(module)) = self.block_module(&segments[0]) {
                return (module, &segments[1..]);
            }
        }
        (self.module, segments)
    }

    /// Resolve a path that names a type, printing what failed when nothing does.
    fn type_path_of(&mut self, segments: &[String], span: Span) -> Option<DefId> {
        let (from, rest) = self.path_root(segments);
        if segments.len() == 1 {
            return self.bare_type(segments, span);
        }
        match self.res.item_path(self.store, from, rest, false, Namespace::Type, span) {
            Ok(def) => Some(def),
            Err(error) => {
                self.diags.error(error.code, span, error.message);
                None
            }
        }
    }

    /// A one-segment type path: the block's own `use` first, then the module's.
    fn bare_type(&mut self, segments: &[String], span: Span) -> Option<DefId> {
        let name = segments.first().map(String::as_str).unwrap_or_default();
        match self.block_type(name) {
            Some(Some(def)) => Some(def),
            Some(None) => {
                self.ambiguous_name(name, Namespace::Type, span);
                None
            }
            None => match self.res.item_path(self.store, self.module, segments, false, Namespace::Type, span) {
                Ok(def) => Some(def),
                Err(error) => {
                    self.diags.error(error.code, span, error.message);
                    None
                }
            },
        }
    }

    /// An open application as the instantiation it names: `Pair<?0>` becomes the
    /// clone codegen has a layout for once `?0` is settled. Anything else is itself.
    fn settle_app(&mut self, ty: Ty, span: Span) -> Ty {
        let Ty::App(id) = ty else { return ty };
        let Some((def, args)) = self.res.apps.get(id as usize).map(|(d, a)| (*d, a.to_vec())) else { return ty };
        let args: Vec<Ty> = args.iter().map(|arg| self.representative(*arg)).collect();
        match self.instantiate_checked(def, &args, span) {
            Some(clone) => Ty::Adt(clone),
            None => ty,
        }
    }

    /// The trait a `dyn` object's type names, checked where an annotation writes
    /// it: a name that is not a trait is refused, and so is a trait whose methods
    /// no table can dispatch.
    fn dyn_trait_of(&mut self, segments: &[String], span: Span) -> Option<DefId> {
        let def = self.type_path_of(segments, span)?;
        if self.res.trait_of(def).is_none() {
            self.diags.error(
                Code::TYPE_MISMATCH,
                span,
                format!("expected trait, found the type `{}`", segments.join("::")),
            );
            return None;
        }
        if let Some((code, reason)) = self.res.object_safety_violation(self.store, def) {
            self.diags.error(
                code,
                span,
                format!("the trait `{}` cannot be made into an object: {reason}", segments.join("::")),
            );
            return None;
        }
        Some(def)
    }

    /// The same resolution with nothing printed: a path is read one way and then
    /// another — `m::P` is a module's type, `E::V` an enum's variant — and a
    /// reading that fails is not an error until both have.
    fn try_type_path(&self, segments: &[String], span: Span) -> Option<DefId> {
        let (from, rest) = self.path_root(segments);
        if segments.len() == 1 {
            return self.lookup_type(segments.first().map(String::as_str).unwrap_or_default());
        }
        self.res.item_path(self.store, from, rest, false, Namespace::Type, span).ok()
    }

    fn try_value_path(&self, segments: &[String], span: Span) -> Option<DefId> {
        let (from, rest) = self.path_root(segments);
        if segments.len() == 1 {
            return self.lookup_value(segments.first().map(String::as_str).unwrap_or_default());
        }
        self.res.item_path(self.store, from, rest, false, Namespace::Value, span).ok()
    }

    /// Whether the reading body may see a field declared on `def`.
    fn field_readable(&self, def: DefId, index: u32) -> bool {
        let Some(adt) = self.res.adt(def) else { return true };
        let Some(field) = adt.variants.first().and_then(|variant| variant.fields.get(index as usize)) else {
            return true;
        };
        self.res.can_read_field(self.store, def, field.vis, self.module)
    }

    fn fresh_var(&mut self, float: bool) -> Ty {
        self.vars.push(VarCell { bound: None });
        match float {
            true => Ty::FloatVar((self.vars.len() - 1) as u32),
            false => Ty::IntVar((self.vars.len() - 1) as u32),
        }
    }

    /// One open generic argument, and the span of the call that left it open.
    fn fresh_generic(&mut self, span: Span) -> Ty {
        self.generic.push((None, span));
        Ty::GenVar((self.generic.len() - 1) as u32)
    }

    /// The type a variable stands for right now, following the chain its
    /// unification wrote.
    fn representative(&self, ty: Ty) -> Ty {
        match ty {
            Ty::IntVar(i) | Ty::FloatVar(i) => match self.vars.get(i as usize).and_then(|cell| cell.bound) {
                Some(bound) => self.representative(bound),
                None => ty,
            },
            // A closure body shares the enclosing body's variable space, so a
            // variable created inside it can outlive the frame that reads it: an
            // index past this frame's list is one this frame did not create.
            Ty::GenVar(i) => match self.generic.get(i as usize).and_then(|(bound, _)| *bound) {
                Some(bound) => self.representative(bound),
                None => ty,
            },
            other => other,
        }
    }

    /// Bind an unsettled argument from a projection it appears in: the impl whose
    /// binding for the projection's name is the type on the other side names the
    /// argument, and exactly one such impl is what makes the inference sound.
    fn infer_through_projection(&mut self, projection: Ty, concrete: Ty) -> Option<Ty> {
        let (id, reference) = match projection {
            Ty::Assoc(id) => (id, None),
            Ty::AssocRef { assoc, mutable } => (assoc, Some(mutable)),
            _ => return None,
        };
        let row = self.res.projection_row(id)?;
        let Ty::GenVar(var) = self.representative(row.self_ty) else { return None };
        if self.generic.get(var as usize).and_then(|(bound, _)| *bound).is_some() {
            return None;
        }
        let concrete = self.representative(concrete);
        if !self.res.is_closed(concrete) {
            return None;
        }
        let binding = match reference {
            None => concrete,
            Some(mutable) => match concrete {
                Ty::Ref { def, mutable: found } if found == mutable => Ty::Adt(def),
                Ty::AppRef { app, mutable: found } if found == mutable => Ty::App(app),
                Ty::PrimRef { elem, mutable: found } if found == mutable => elem.ty(),
                _ => return None,
            },
        };
        let name = self.store.get_str(row.name)?.to_owned();
        let mut sources = self.res.assoc_sources(row.trait_def, &name, binding);
        if sources.len() != 1 {
            return None;
        }
        let source = sources.pop()?;
        self.generic.get_mut(var as usize)?.0 = Some(source);
        Some(self.projection(projection))
    }

    /// An associated type with its self type settled: `T::Buffer` under `T = u8`
    /// is the type `u8`'s impl binds, which is what makes the second parameter of
    /// `fn twice<T: Sealed>(x: T, b: &mut T::Buffer)` read as `&mut Count` once
    /// the first argument has settled `T`. A projection whose self type is still
    /// open stays one, and the body's finalisation refuses it rather than letting
    /// a type with no layout reach MIR.
    fn projection(&mut self, ty: Ty) -> Ty {
        let (id, reference) = match ty {
            Ty::Assoc(id) => (id, None),
            Ty::AssocRef { assoc, mutable } => (assoc, Some(mutable)),
            _ => return ty,
        };
        let Some(row) = self.res.projection_row(id) else { return ty };
        let self_ty = self.representative(row.self_ty);
        if !self.res.is_closed(self_ty) {
            return ty;
        }
        let name = self.store.get_str(row.name).unwrap_or_default().to_owned();
        let Some(resolved) = self.res.assoc_unique(&mut *self.store, self_ty, row.trait_def, &name) else {
            return ty;
        };
        match reference {
            None => resolved,
            Some(mutable) => match resolved {
                Ty::Adt(def) => Ty::Ref { def, mutable },
                Ty::App(app) => Ty::AppRef { app, mutable },
                Ty::Assoc(id) => Ty::AssocRef { assoc: id, mutable },
                // `type Buffer = i64` with a `&mut T::Buffer` parameter: the
                // reference is to the number the binding named, which is what
                // `&u8` is everywhere else. Any other binding is a type no
                // reference here points at, and the projection stays for the
                // finalisation to refuse by name.
                other => match ElemTy::of(other) {
                    Some(elem) if !elem.is_open() => Ty::PrimRef { elem, mutable },
                    _ => ty,
                },
            },
        }
    }

    /// Unify two types, returning the type they agree on. `None` is a mismatch,
    /// and the caller reports it where it knows what it expected.
    fn unify(&mut self, a: Ty, b: Ty) -> Option<Ty> {
        let a = self.projection(self.representative(a));
        let b = self.projection(self.representative(b));
        let b = self.representative(b);
        // Two names for one type agree, and saying so is what keeps a variable from
        // being bound to itself: a chain that leads back to its own start would
        // otherwise recurse forever (`fn probe<T>() -> T { loop {} }` with `let f =
        // || probe();` unifies the creator's slot with the call's own argument).
        if a == b {
            return Some(a);
        }
        // A projection over an argument that is not settled yet, meeting a
        // concrete type: the impl that binds that type is what settles the
        // argument. `fn get<T: Sealed>(b: &mut T::Buffer, v: T)` called with the
        // borrow first is the shape — rustc infers `T` from the binding, and so
        // does this, through the one impl whose binding is the type it met.
        if let Some(joined) = self.infer_through_projection(a, b) {
            return Some(joined);
        }
        if let Some(joined) = self.infer_through_projection(b, a) {
            return Some(joined);
        }
        match (a, b) {
            // A diverging expression takes any type: that is what lets
            // `if c { return 1 } else { 2 }` type.
            (Ty::Never, other) | (other, Ty::Never) => Some(other),
            // An open generic argument unifies with whatever it meets: that is
            // how `fn id<T>(x: T) -> T` called as `id(1)` settles T on the
            // argument, and how an expected type settles it on the result.
            // A reference to an open generic argument settles on the reference it
            // meets: `&p` against `&T`.
            (Ty::GenRef { var, mutable }, other) | (other, Ty::GenRef { var, mutable }) => {
                let pointee = match other {
                    Ty::Ref { def, mutable: mutability } if mutability == mutable => Ty::Adt(def),
                    Ty::AppRef { app, mutable: mutability } if mutability == mutable => Ty::App(app),
                    // A reference to a number is what `mem::swap(&mut x, &mut y)`
                    // hands a `&mut T`: the pointee is the number, not the
                    // reference, so `T` settles on it and the instantiation is
                    // `swap::<u64>`. A slice and a `str` have no pointee type of
                    // their own here, so a `&mut T` written for one stays open and
                    // the call is refused rather than instantiated wrongly.
                    Ty::PrimRef { elem, mutable: mutability } if mutability == mutable => elem.ty(),
                    Ty::Ptr(row) => *self.store.pointees.get(row as usize)?,
                    _ => return None,
                };
                match self.generic[var as usize].0 {
                    // Already settled: the pointee has to agree with what the
                    // variable holds, and the *reference* is what the two types
                    // agree on — returning the pointee here typed a borrow as the
                    // thing it borrowed.
                    Some(bound) => self.unify(bound, pointee).map(|_| other),
                    None => {
                        self.generic[var as usize].0 = Some(pointee);
                        Some(other)
                    }
                }
            }
            // Two addresses are one type when their pointees are, whatever order
            // the pool interned them in: a standard library primitive's return type
            // is built from a settled argument on one path and from a variable on
            // another, and both name the same address.
            (Ty::Ptr(left), Ty::Ptr(right)) => {
                let left = *self.store.pointees.get(left as usize)?;
                let right = *self.store.pointees.get(right as usize)?;
                let joined = self.unify(left, right)?;
                Some(Ty::Ptr(self.store.intern_pointee(joined)))
            }
            (Ty::GenVar(i), other) | (other, Ty::GenVar(i)) => match self.generic[i as usize].0 {
                Some(bound) => self.unify(bound, other),
                None => {
                    self.generic[i as usize].0 = Some(other);
                    Some(other)
                }
            },
            // Two open variables join at the *lower* index. A closure body's
            // variables are appended after its creating body's, so the creator can
            // only write into the lower one: keeping the higher index would lose a
            // type the creator settles later (`let h = || 7; let x: i64 = h();`).
            (Ty::IntVar(i), Ty::IntVar(j)) => match i == j {
                true => Some(a),
                false => {
                    let (keep, join) = match i < j {
                        true => (i, j),
                        false => (j, i),
                    };
                    if let Some(cell) = self.vars.get_mut(join as usize) { cell.bound = Some(Ty::IntVar(keep)); }
                    Some(Ty::IntVar(keep))
                }
            },
            (Ty::IntVar(i), Ty::Int(t)) => {
                if let Some(cell) = self.vars.get_mut(i as usize) { cell.bound = Some(Ty::Int(t)); }
                Some(Ty::Int(t))
            }
            (Ty::Int(t), Ty::IntVar(i)) => {
                if let Some(cell) = self.vars.get_mut(i as usize) { cell.bound = Some(Ty::Int(t)); }
                Some(Ty::Int(t))
            }
            (Ty::FloatVar(i), Ty::FloatVar(j)) => match i == j {
                true => Some(a),
                false => {
                    let (keep, join) = match i < j {
                        true => (i, j),
                        false => (j, i),
                    };
                    if let Some(cell) = self.vars.get_mut(join as usize) { cell.bound = Some(Ty::FloatVar(keep)); }
                    Some(Ty::FloatVar(keep))
                }
            },
            (Ty::FloatVar(i), Ty::Float(t)) => {
                if let Some(cell) = self.vars.get_mut(i as usize) { cell.bound = Some(Ty::Float(t)); }
                Some(Ty::Float(t))
            }
            (Ty::Float(t), Ty::FloatVar(i)) => {
                if let Some(cell) = self.vars.get_mut(i as usize) { cell.bound = Some(Ty::Float(t)); }
                Some(Ty::Float(t))
            }
            (Ty::Int(x), Ty::Int(y)) if x == y => Some(a),
            (Ty::Float(x), Ty::Float(y)) if x == y => Some(a),
            (Ty::Bool, Ty::Bool) => Some(Ty::Bool),
            (Ty::Unit, Ty::Unit) => Some(Ty::Unit),
            (Ty::Adt(a), Ty::Adt(b)) if a == b => Some(Ty::Adt(a)),
            // A closure, a pointer signature, a function item and a captured
            // address are closed: two of them agree when they are the same one.
            (Ty::Closure(a), Ty::Closure(b)) if a == b => Some(Ty::Closure(a)),
            (Ty::FnPtr(a), Ty::FnPtr(b)) if a == b => Some(Ty::FnPtr(a)),
            (Ty::FnItem(a), Ty::FnItem(b)) if a == b => Some(Ty::FnItem(a)),
            (Ty::Ptr(a), Ty::Ptr(b)) if a == b => Some(Ty::Ptr(a)),
            (Ty::Box(a), Ty::Box(b)) if a == b => Some(Ty::Box(a)),
            (Ty::Ref { def: a, mutable: m }, Ty::Ref { def: b, mutable: n }) if a == b && m == n => Some(Ty::Ref { def: a, mutable: m }),
            // `&0` against `&u8`, or a `get`'s `Option<&u8>` against the same: the
            // element is what settles, and the reference the two agree on.
            (Ty::PrimRef { elem: a, mutable: m }, Ty::PrimRef { elem: b, mutable: n }) if m == n => {
                self.unify_elem(a, b).map(|elem| Ty::PrimRef { elem, mutable: m })
            }
            (Ty::OptRef { elem: a, mutable: m }, Ty::OptRef { elem: b, mutable: n }) if m == n => {
                self.unify_elem(a, b).map(|elem| Ty::OptRef { elem, mutable: m })
            }
            // `Option<T>` against `Option<u32>` settles `T`: that is what makes
            // `fn f() -> Option<u32> { …parse().ok() }` type, where the payload was
            // an open literal until the body's return type met it.
            (Ty::Option { elem: a }, Ty::Option { elem: b }) => {
                self.unify_elem(a, b).map(|elem| Ty::Option { elem })
            }
            (Ty::Vec { elem: a }, Ty::Vec { elem: b }) => self.unify_elem(a, b).map(|elem| Ty::Vec { elem }),
            (Ty::RawPtr { elem: a, mutable: m }, Ty::RawPtr { elem: b, mutable: n }) if m == n => {
                self.unify_elem(a, b).map(|elem| Ty::RawPtr { elem, mutable: m })
            }
            // `*const T` meets `*mut T` only as the shared pointer it can be read
            // as, which is rustc's own coercion.
            (Ty::RawPtr { elem: a, mutable: true }, Ty::RawPtr { elem: b, mutable: false }) => {
                self.unify_elem(a, b).map(|elem| Ty::RawPtr { elem, mutable: false })
            }
            (Ty::RawPtr { elem: a, mutable: false }, Ty::RawPtr { elem: b, mutable: true }) => {
                self.unify_elem(a, b).map(|elem| Ty::RawPtr { elem, mutable: false })
            }
            // A reference to an instantiation that is still an application (`&w`
            // before the body is finalised) and a reference to the clone it names
            // are one type: the pointee is what has to agree, and it agrees under
            // the general rule below.
            (Ty::Ref { def, mutable: m }, Ty::AppRef { app, mutable: n }) if m == n => {
                self.unify(Ty::Adt(def), Ty::App(app))?;
                Some(a)
            }
            (Ty::AppRef { app, mutable: m }, Ty::Ref { def, mutable: n }) if m == n => {
                self.unify(Ty::App(app), Ty::Adt(def))?;
                Some(b)
            }
            (Ty::AppRef { app: x, mutable: m }, Ty::AppRef { app: y, mutable: n }) if m == n => {
                let (dx, ax) = self.res.apps.get(x as usize).map(|(d, a)| (*d, a.to_vec()))?;
                let (dy, ay) = self.res.apps.get(y as usize).map(|(d, a)| (*d, a.to_vec()))?;
                if dx != dy || ax.len() != ay.len() {
                    return None;
                }
                for (left, right) in ax.iter().zip(ay.iter()) {
                    self.unify(*left, *right)?;
                }
                Some(a)
            }
            (Ty::App(x), Ty::AppRef { app: y, mutable: _ }) => {
                let (dx, ax) = self.res.apps.get(x as usize).map(|(d, a)| (*d, a.to_vec()))?;
                let (dy, ay) = self.res.apps.get(y as usize).map(|(d, a)| (*d, a.to_vec()))?;
                if dx != dy || ax.len() != ay.len() {
                    return None;
                }
                for (left, right) in ax.iter().zip(ay.iter()) {
                    self.unify(*left, *right)?;
                }
                Some(b)
            }
            (Ty::AppRef { app: y, mutable: _ }, Ty::App(x)) => {
                let (dx, ax) = self.res.apps.get(x as usize).map(|(d, a)| (*d, a.to_vec()))?;
                let (dy, ay) = self.res.apps.get(y as usize).map(|(d, a)| (*d, a.to_vec()))?;
                if dx != dy || ax.len() != ay.len() {
                    return None;
                }
                for (left, right) in ax.iter().zip(ay.iter()) {
                    self.unify(*left, *right)?;
                }
                Some(a)
            }
            // Two arrays agree when their element and length agree. Two slices agree
            // when their element does, and a `&mut [T]` where a `&[T]` is wanted is
            // rustc's coercion: one LLVM type covers both.
            (Ty::Array { elem: x, len: n }, Ty::Array { elem: y, len: m }) if n == m => {
                let elem = self.unify_elem(x, y)?;
                Some(Ty::Array { elem, len: n })
            }
            (Ty::Slice { elem: x, mutable: m }, Ty::Slice { elem: y, mutable: n }) => {
                let elem = self.unify_elem(x, y)?;
                match (m, n) {
                    (true, false) => Some(Ty::Slice { elem, mutable: false }),
                    (false, true) => None,
                    _ => Some(Ty::Slice { elem, mutable: m }),
                }
            }
            // Two applications of one template agree when their arguments agree:
            // `Pair<?0>` against `Pair<i64>` is what lets an expected type settle
            // the open arguments of a literal.
            (one, other) => {
                let (def, args) = self.decompose(one)?;
                let (other_def, other_args) = self.decompose(other)?;
                if def != other_def || args.len() != other_args.len() {
                    return None;
                }
                for (left, right) in args.iter().zip(other_args.iter()) {
                    self.unify(*left, *right)?;
                }
                Some(one)
            }
        }
    }

    /// How a still-open variable prints in a diagnostic: rustc writes the
    /// fallback, and so does this.
    fn shown(&self, ty: Ty) -> String {
        match self.representative(ty) {
            Ty::IntVar(_) => IntTy::I32.name().to_owned(),
            Ty::FloatVar(_) => "f64".to_owned(),
            Ty::GenVar(_) => "{generic}".to_owned(),
            other => self.ty_text(other),
        }
    }

    /// How a type reads in a diagnostic, with the store's own names for the types
    /// whose rows live there: a closure, a pointer signature and a function item.
    fn ty_text(&self, ty: Ty) -> String {
        match self.representative(ty) {
            Ty::Closure(id) => self
                .store
                .closures
                .get(id as usize)
                .map(|row| row.name.clone())
                .unwrap_or_else(|| "{closure}".to_owned()),
            Ty::FnPtr(id) => match self.store.fn_ptrs.get(id as usize) {
                Some(sig) => {
                    let params: Vec<String> = sig.params.iter().map(|ty| self.ty_text(*ty)).collect();
                    format!("fn({}) -> {}", params.join(", "), self.ty_text(sig.ret))
                }
                None => "{function pointer}".to_owned(),
            },
            Ty::FnItem(def) => match self.store.def_name(def) {
                Some(name) => format!("{{fn {name}}}"),
                None => "{function}".to_owned(),
            },
            Ty::Ptr(id) => match self.store.pointees.get(id as usize) {
                Some(ty) => format!("&{}", self.ty_text(*ty)),
                None => "&{temporary}".to_owned(),
            },
            Ty::Box(id) => match self.store.pointees.get(id as usize) {
                Some(ty) => format!("Box<{}>", self.ty_text(*ty)),
                None => "Box<{struct}>".to_owned(),
            },
            // A reference to a container names the pointee: `&mut [u8; 4]`, not
            // `&mut {struct}`. Its row is in the store this checker holds.
            Ty::RefTo { pointee, mutable } => match self.store.pointee_of(pointee) {
                Some(ty) => format!("{}{}", if mutable { "&mut " } else { "&" }, self.ty_text(ty)),
                None if mutable => "&mut {struct}".to_owned(),
                None => "&{struct}".to_owned(),
            },
            Ty::Tuple(index) => match self.store.tuple_of(index) {
                Some(elements) => {
                    let listed: Vec<String> = elements.iter().map(|element| self.ty_text(*element)).collect();
                    match elements.len() {
                        1 => format!("({},)", listed[0]),
                        _ => format!("({})", listed.join(", ")),
                    }
                }
                None => "{tuple}".to_owned(),
            },
            other => self.res.ty_name(other),
        }
    }

    fn mismatch<T>(&mut self, span: Span, expected: Ty, found: Ty) -> Result<T, ()> {
        let message = format!("mismatched types: expected `{}`, found `{}`", self.shown(expected), self.shown(found));
        self.diags.error(Code::TYPE_MISMATCH, span, message);
        Err(())
    }

    fn expect(&mut self, span: Span, ty: Ty, expected: Option<Ty>) -> Result<Ty, ()> {
        match expected {
            None => Ok(self.representative(ty)),
            Some(expected) => {
                // A diverging expression keeps `!` where the position has no type of
                // its own yet — an open slot, which is what a closure that declared
                // no return type holds — so that slot settles on `!` instead of
                // staying open (`let a = || loop {};`). Where the position *does*
                // ask for a type, that type is the expression's answer: an annotated
                // `let` stores what it declared, not `!`. (A struct field's operand is
                // a separate, pre-existing defect: KRI-156.)
                // A `&str` where a `&[u8]` is expected is the same two words, so it
                // is accepted rather than refused: `core::fmt`'s `write_str` takes the
                // bytes, and a literal is how source writes them.
                if matches!(self.representative(ty), Ty::Str)
                    && matches!(
                        self.representative(expected),
                        Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false }
                    )
                {
                    return Ok(self.representative(expected));
                }
                // The same position filled by an owned `String` (serde's build
                // script writes one): the value keeps its own type here so
                // `coerce` can build the byte view while it is still the text
                // type it started as.
                if (self.representative(ty) == Ty::String || self.is_text_ty(ty))
                    && matches!(
                        self.representative(expected),
                        Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false }
                    )
                {
                    return Ok(self.representative(ty));
                }
                // Where rustc writes `impl AsRef<OsStr>` or `impl AsRef<Path>`, this
                // build writes a `&str`: an `OsString`, `OsStr`, `Path`, `PathBuf` or
                // `String` in that position is a view of its own bytes, which `coerce`
                // builds. And `&OsString` where a `&OsStr` is wanted — and `&PathBuf`
                // where a `&Path` is — is rustc's `Deref`, the same pointer under
                // another type. Both are accepted here and rewritten there, which is
                // why the value keeps its own type: `coerce` can only build the view
                // while the expression is still the text type it started as.
                if self.representative(expected) == Ty::Str && self.is_text_ty(ty) {
                    return Ok(self.representative(ty));
                }
                if let (Ty::Ref { def: want, mutable: false }, Ty::Ref { def: got, mutable: false }) =
                    (self.representative(expected), self.representative(ty))
                {
                    let borrowed = self.store.prelude.is_some_and(|prelude| {
                        (want == prelude.os_str && got == prelude.os_string) || (want == prelude.path && got == prelude.path_buf)
                    });
                    if borrowed {
                        return Ok(self.representative(ty));
                    }
                }
                // A concrete reference where a trait object is expected: the
                // coercion (`coerce`) unsizes it, so the expect keeps the
                // concrete type here and lets the caller rewrite it.
                if matches!(self.representative(expected), Ty::Dyn { .. })
                    && matches!(self.representative(ty), Ty::Ref { .. } | Ty::AppRef { .. } | Ty::Box(_) | Ty::Dyn { .. })
                {
                    return Ok(self.representative(ty));
                }
                let diverges = matches!(self.representative(ty), Ty::Never);
                let open = matches!(
                    self.representative(expected),
                    Ty::GenVar(_) | Ty::IntVar(_) | Ty::FloatVar(_)
                );
                match self.unify(ty, expected) {
                    Some(_) if diverges && open => Ok(Ty::Never),
                    Some(ty) => Ok(self.representative(ty)),
                    None => self.mismatch(span, expected, ty),
                }
            }
        }
    }

    fn declare_params(&mut self, sig: &FnSig, names: &[ParamName]) -> Vec<LocalId> {
        let mut declared = Vec::with_capacity(sig.params.len());
        for (index, ty) in sig.params.iter().copied().enumerate() {
            let name = names.get(index).map(|p| p.name.clone()).unwrap_or_else(|| format!("arg{index}"));
            let span = names.get(index).map(|p| p.span).unwrap_or(Span::DUMMY);
            // A parameter is assignable only when its pattern says `mut`, exactly
            // as rustc has it: `fn f(x: i32) { x = 2; }` is E0384.
            let mutable = names.get(index).map(|p| p.mutable).unwrap_or(false);
            // One name, one parameter: rustc's E0415. Two parameters named `x`
            // made the second shadow the first, so `f(1, 2)` read 2 and compiled.
            if self.locals.iter().any(|local| local.param && local.name == name) {
                self.diags.error(
                    Code::DUPLICATE_PARAMETER,
                    span,
                    format!("identifier `{name}` is bound more than once in this parameter list"),
                );
                continue;
            }
            self.locals.push(LocalDecl {
                name,
                ty,
                mutable,
                param: true,
                span,
                scope: 0,
                moved: false,
                init: true,
                assigned: true,
                untyped: false,
            });
            declared.push((self.locals.len() - 1) as LocalId);
        }
        declared
    }

    /// The binding a bare name resolves to: the most recent declaration of it in
    /// this block or any block enclosing it.
    fn lookup_local(&self, name: &str) -> Option<LocalId> {
        let found = self
            .locals
            .iter()
            .enumerate()
            .rev()
            .find(|(index, local)| {
                local.name == name
                    && self.scopes.contains(&local.scope)
                    // A constant's initialiser runs at compile time: the body's
                    // own bindings are not in its scope, but the constants
                    // materialised for the body are.
                    && (!self.in_const || self.const_locals.iter().any(|(_, constant)| *constant as usize == *index))
            })
            .map(|(index, _)| index as LocalId);
        // A `use` written in a block inside the binding's own block is an inner
        // scope, and an inner scope's import shadows the binding: rustc resolves
        // `{ use a::*; f }` to `a::f` even when the body around it declares `f`.
        if let Some(local) = found {
            if let Some((scope, _)) = self.block_name_scope(name, Namespace::Value) {
                if self.locals[local as usize].scope < scope {
                    return None;
                }
            }
        }
        found
    }

    /// A whole-value read of a struct or an enum moves it; a second read is
    /// rustc's E0382. Numbers, `bool`s and references are `Copy` and never move.
    fn move_out(&mut self, local: LocalId, span: Span) -> Result<(), ()> {
        if self.no_move {
            return Ok(());
        }
        self.read_initialized(local, span)?;
        // A `const` is a value, not a binding: every read of it is a copy of the
        // constant, so two reads are two values and the second is not a use of a
        // moved binding — rustc copies the constant at each use for the same reason.
        // Nothing this build accepts can own memory (`not_constant` refuses an
        // initialiser that allocates or runs code, and `Vec::new()` builds an empty
        // vector), so a copy shares no buffer with the constant or with another copy.
        if self
            .const_locals
            .iter()
            .find(|(_, constant)| *constant == local)
            .and_then(|(def, _)| self.res.value_item(*def))
            .is_some_and(|item| !item.is_static)
        {
            return Ok(());
        }
        let ty = self.representative(self.locals[local as usize].ty);
        let moved = match ty {
            // An applied type is a struct or an enum too: `Wrap { v: 1 }.bump()`
            // moves the wrapper exactly as a plain struct's method does. An array
            // of a struct moves with it — `[P; N]` is not `Copy`, and rustc's
            // E0382 for a second use of it is the rule `is_copy` already states.
            // A vector owns its buffer, so a whole-value read of one moves it, and
            // so does the `Option` holding a bindable payload. An array of a
            // struct is moved here whatever the struct's own `Copy` impl says — the
            // one case below is a bare struct or enum.
            //
            // A struct or an enum that implements `Copy` is read rather than
            // moved: `#[derive(Copy)]` is exactly what makes the second use of a
            // value legal, and this build honours it here.
            Ty::Adt(_) | Ty::App(_) if self.res.is_copy(ty) => false,
            Ty::Adt(_) | Ty::App(_) | Ty::Vec { .. } | Ty::String | Ty::Option { elem: ElemTy::Adt(_) } | Ty::Array { elem: ElemTy::Adt(_), .. } => {
                let decl = &mut self.locals[local as usize];
                let was = decl.moved;
                decl.moved = true;
                was
            }
            // A box owns its allocation: moving the value out of it, or passing it
            // by value, consumes the binding, and a second use is E0382.
            Ty::Box(_) => {
                let decl = &mut self.locals[local as usize];
                let was = decl.moved;
                decl.moved = true;
                was
            }
            // A `Box<dyn Trait>` owns its allocation exactly as a `Box<T>` does:
            // it is move-only, and a use after the move reads a pointer the new
            // owner may already have released.
            Ty::Dyn { owned: true, .. } => {
                let decl = &mut self.locals[local as usize];
                let was = decl.moved;
                decl.moved = true;
                was
            }
            // A closure that captured a value it cannot copy is consumed by a call,
            // for the same reason a struct is.
            Ty::Closure(id) if !self.is_copy_ty(Ty::Closure(id)) => {
                let decl = &mut self.locals[local as usize];
                let was = decl.moved;
                decl.moved = true;
                was
            }
            _ => false,
        };
        if moved {
            let name = self.locals[local as usize].name.clone();
            self.diags.error(Code::USE_OF_MOVED, span, format!("borrow of moved value: `{name}`"));
            return Err(());
        }
        Ok(())
    }

    /// A read of a binding no assignment has reached is rustc's E0381. Rustc
    /// words the two cases apart for the reader: a binding nothing has written
    /// yet is `isn't initialized`, and one a path skipped is
    /// `is possibly-uninitialized`.
    fn read_initialized(&mut self, local: LocalId, span: Span) -> Result<(), ()> {
        let decl = &self.locals[local as usize];
        if decl.init {
            return Ok(());
        }
        let (name, assigned) = (decl.name.clone(), decl.assigned);
        let what = match assigned {
            true => "is possibly-uninitialized",
            false => "isn't initialized",
        };
        self.diags.error(Code::USE_OF_UNINITIALIZED, span, format!("used binding `{name}` {what}"));
        Err(())
    }

    /// Any use of a place whose value was moved out — a read of a field, a write
    /// through it, a borrow of it — is rustc's E0382: once the value is gone,
    /// every part of it is gone.
    fn use_place(&mut self, local: LocalId, span: Span) -> Result<(), ()> {
        self.read_initialized(local, span)?;
        if self.locals[local as usize].moved {
            let name = self.locals[local as usize].name.clone();
            self.diags.error(Code::USE_OF_MOVED, span, format!("borrow of moved value: `{name}`"));
            return Err(());
        }
        Ok(())
    }

    /// The associated-type bindings an instantiation breaks, reported: `I:
    /// IntoIterator<Item = Comparator>` asks what the instantiation's associated
    /// type *is*, not only that it implements the trait, and a bound nothing here can
    /// answer is said outright rather than called a mismatch.
    fn report_assoc_bounds(&mut self, template: DefId, args: &[Ty], span: Span) -> bool {
        let params = self.res.params(template).to_vec();
        let broken = self.res.broken_assoc_bounds(self.store, &params, args);
        let Some((arg, trait_def, name, want, found)) = broken.into_iter().next() else { return true };
        self.res.reported_assoc = Some((arg, trait_def, name.clone()));
        let trait_name = self.res.trait_name(self.store, trait_def);
        let arg_name = self.shown(arg);
        let want_name = self.res.ty_name(want);
        let message = match found {
            Some(found) => {
                let found_name = self.res.ty_name(found);
                format!("the trait bound `{arg_name}: {trait_name}` is not satisfied: the associated type `{name}` is `{found_name}`, not `{want_name}`")
            }
            None => format!("the trait bound `{arg_name}: {trait_name}` is not satisfied: nothing here binds the associated type `{name}`, and the bound asks for `{want_name}`"),
        };
        self.diags.error(Code::ASSOC_TYPE_MISMATCH, span, message);
        false
    }

    /// The instantiation a template and a tuple of arguments name, or `None` with
    /// the reason reported: an infinite type (`E0072`), a chain that never ends, or
    /// an argument that breaks one of the template's bounds (`E0277`).
    /// The type a written type-argument list instantiates: the arguments on a
    /// type in a call path are that type's, and the call is reached through the
    /// instantiation. A count that is not the type's parameters is rustc's
    /// `E0107`, and an argument that does not read as a type is its own refusal.
    fn written_type_args(&mut self, def: DefId, name: &str, type_args: &[TySrc], span: Span) -> Option<Ty> {
        let expected = self.res.params(def).len();
        if expected != type_args.len() {
            self.diags.error(
                Code::GENERIC_ARGS,
                span,
                format!("wrong number of type arguments for `{name}`: expected {expected}, found {}", type_args.len()),
            );
            return None;
        }
        // Each written argument is read at the slot the template declared for it:
        // `Cell::<Mark, 3>::filled(..)` names a type and then a value, and a slot
        // read by spelling would refuse the length it exists to carry.
        let slots = self.res.params(def).to_vec();
        let mut concrete = Vec::with_capacity(type_args.len());
        for (argument, slot) in type_args.iter().zip(&slots) {
            concrete.push(self.arg_of(argument, slot, name, span)?);
        }
        self.instantiate_checked(def, &concrete, span).map(Ty::Adt)
    }

    fn instantiate_checked(&mut self, template: DefId, args: &[Ty], span: Span) -> Option<DefId> {
        let params = self.res.params(template).to_vec();
        for (arg, bound, bound_args) in self.res.broken_bounds(template, args) {
            let trait_name = self.res.bound_name(bound, &bound_args, &params);
            let arg_name = self.res.ty_name(arg);
            self.diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                span,
                format!("the trait bound `{arg_name}: {trait_name}` is not satisfied"),
            );
            return None;
        }
        if !self.report_assoc_bounds(template, args, span) {
            return None;
        }
        if let Some((kind, message)) = self.broken_call_bound(template, args, span) {
            let code = match kind {
                // A closure that only implements a weaker call trait gets rustc's
                // own code for it; anything else is the general unmet bound.
                Some(_) => Code::CLOSURE_KIND_MISMATCH,
                None => Code::TRAIT_NOT_IMPLEMENTED,
            };
            self.diags.error(code, span, message);
            return None;
        }
        match self.res.instantiate(self.store, template, args) {
            Some(clone) => {
                // Substitution composes: `Pair<[i64; 40000]>` writes a length of 2
                // per field and is 80000 elements once the argument is in place.
                if !self.instance_len_ok(Ty::Adt(clone), span, "an instance") {
                    return None;
                }
                Some(clone)
            }
            None => {
                busty_resolve::report_instantiation_failure(self.store, self.res, template, span, self.diags);
                None
            }
        }
    }

    /// The call-trait bounds an instantiation breaks: `F: Fn(i64) -> i64` holds for
    /// a closure whose own kind is at least as strong and whose signature is the
    /// same, and for a function pointer or a function item with that signature.
    /// Nothing else in this build implements the call traits, and no user `impl` of
    /// one can appear: they are a language feature, not a trait this crate declares.
    fn broken_call_bound(&mut self, template: DefId, args: &[Ty], _span: Span) -> Option<(Option<CallKind>, String)> {
        let params = self.res.params(template).to_vec();
        call_bound_failure(self.store, self.res, &params, args)
    }
    /// The type a name in type position stands for: `Self` in a method body, a
    /// parameter of the body's own item, or a type this crate declares.
    fn type_path(&mut self, name: &str, span: Span) -> Result<Ty, ()> {
        if name == "Self" {
            return match self.self_ty {
                Some(self_ty) => Ok(self_ty),
                None => {
                    self.diags.error(Code::SELF_OUTSIDE_IMPL, span, "can't use `Self` outside of an impl or trait");
                    Err(())
                }
            };
        }
        if let Some(ty) = self.param_ty(name) {
            return Ok(ty);
        }
        match self.lookup_type(name) {
            Some(def) => Ok(Ty::Adt(def)),
            None => {
                if !self.ambiguous_name(name, Namespace::Type, span) {
                    self.diags.error(Code::TYPE_NOT_FOUND, span, format!("cannot find type `{name}` in this scope"));
                }
                Err(())
            }
        }
    }

    /// The template a type names and the arguments its fields are written in:
    /// `('Pair', [i32])` for `Pair<i32>`, and no arguments for a primitive.
    fn decompose(&self, ty: Ty) -> Option<(DefId, Vec<Ty>)> {
        self.res.decompose(ty)
    }


    /// `text.split(sep)` over a `&str`, which a `String` reaches through its own
    /// view: the answer is the prelude's `Split`, and the separator has to be one
    /// ASCII byte.
    fn str_split(&mut self, receiver: TExpr, sep: &ExprTree, span: Span) -> Result<TExpr, ()> {
        let Some(prelude) = self.store.prelude else { return Err(()) };
        let sep = self.check_expr(sep, Some(Ty::Char))?;
        let sep = self.coerce(span, Ty::Char, sep)?;
        // The walk compares one byte at a time, so the separator has to be one
        // byte: a wider `char` would need the scan to compare a sequence and this
        // build would answer the wrong segments. A literal below 0x80 is the whole
        // surface, and the corpus README names the bound.
        if !matches!(sep.kind, TExprKind::Char(value) if value < 0x80) {
            refusal(self.diags, span, "a `split` separator that is not an ASCII character literal");
            return Err(());
        }
        Ok(TExpr {
            ty: Ty::Adt(prelude.split),
            span,
            kind: TExprKind::StrSplit { value: Box::new(receiver), sep: Box::new(sep) },
        })
    }

    fn adt(&self, def: DefId) -> Option<AdtDef> {
        self.res.adt(def).cloned()
    }

    fn sig_of(&self, def: DefId) -> Option<FnSig> {
        self.res.sig(def).cloned()
    }

    fn layout_index(&self, def: DefId, variant: u32, field: u32) -> Option<u32> {
        self.res.layout(def).and_then(|layout| layout.llvm_index(variant, field))
    }

    /// Whether a path's first segment puts it in associated-type position: `Self`
    /// or a type parameter of the item this body belongs to.
    fn assoc_base(&self, base: &str) -> bool {
        base == "Self" && self.self_ty.is_some()
            || self.res.params(self.param_owner).iter().any(|param| param.name == base)
    }

    /// The type an associated type names in a body: the binding the self type's
    /// `impl` gives it. Ambiguity is rustc's `E0221` and an absent binding its
    /// `E0220`, because the two are different mistakes.
    fn assoc_type_in(&mut self, base: &str, name: &str, span: Span) -> Option<Ty> {
        let self_ty = match base {
            "Self" => self.self_ty?,
            other => self.param_ty(other)?,
        };
        // The enclosing impl's own trait decides first — and the trait that
        // *declares* the name, which a supertrait may be: `impl Encode for u8` with
        // `Encode: Sealed` binds nothing, and `Self::Buffer` is `Sealed`'s.
        if let Some(owner) = self.owner_trait {
            if let Some(trait_def) = self.res.assoc_declaring(owner, name) {
                return self.assoc_binding_in(self_ty, trait_def, name, span);
            }
        }
        let self_ty = self.projection(self_ty);
        if !self.res.is_closed(self_ty) {
            refusal(
                self.diags,
                span,
                &format!("the associated type `{name}` of a type the instantiation does not settle"),
            );
            return None;
        }
        // No enclosing trait declares it, so any trait's binding answers: two
        // different ones make the name ambiguous, which is rustc's `E0223`.
        let mut found = self.res.assoc_bindings(&mut *self.store, self_ty, None, name);
        match found.len() {
            1 => found.pop(),
            0 => {
                self.diags.error(
                    Code::ASSOC_TYPE_NOT_FOUND,
                    span,
                    format!("associated type `{name}` not found for `{}`", self.shown(self_ty)),
                );
                None
            }
            _ => {
                self.diags.error(
                    Code::ASSOC_TYPE_AMBIGUOUS,
                    span,
                    format!("ambiguous associated type `{name}` for `{}`: more than one trait declares it", self.shown(self_ty)),
                );
                None
            }
        }
    }

    /// The binding a trait gives `name` for `self_ty`, read from the impl that
    /// answers. The one place a projection becomes a real type in a body.
    fn assoc_binding_in(&mut self, self_ty: Ty, trait_def: DefId, name: &str, span: Span) -> Option<Ty> {
        let self_ty = self.projection(self_ty);
        if !self.res.is_closed(self_ty) {
            refusal(
                self.diags,
                span,
                &format!("the associated type `{name}` of a type the instantiation does not settle"),
            );
            return None;
        }
        match self.res.assoc_unique(&mut *self.store, self_ty, trait_def, name) {
            Some(ty) => Some(ty),
            None => {
                self.diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    span,
                    format!(
                        "the trait bound `{}: {}` is not satisfied: the associated type `{name}` has no binding without it",
                        self.shown(self_ty),
                        self.res.trait_name(self.store, trait_def)
                    ),
                );
                None
            }
        }
    }

    fn param_ty(&self, name: &str) -> Option<Ty> {
        let index = self.res.params(self.param_owner).iter().position(|param| param.name == name)?;
        self.subst.get(index).copied()
    }

    /// One field of a type this crate declares: its LLVM slot and its type, with
    /// the type's own instantiation substituted in.
    fn field_of(&mut self, ty: Ty, field: &FieldName, span: Span) -> Result<(u32, Ty), ()> {
        // A tuple's fields are its positions: `.0` is the first element, and a
        // name (`t.x`) is rustc's E0609 on a tuple. A reference to a tuple
        // reads the same fields: `t.0` on `t: &(u64, u64)` (ryu's `mul`
        // argument) is the element, not a missing field on the reference.
        let tuple_ty = match self.representative(ty) {
            Ty::RefTo { pointee, .. } => self.store.pointee_of(pointee).map(|pointee| self.representative(pointee)),
            // A written `&(u64, u64)` annotation lowers to a `PrimRef` over
            // the tuple element (the tuple is an `ElemTy`), so the reference
            // is read through its element here too.
            Ty::PrimRef { elem, .. } => Some(elem.ty()),
            other => Some(other),
        };
        if let Some(Ty::Tuple(index)) = tuple_ty {
            let elements = self.store.tuple_of(index).map(|row| row.to_vec()).unwrap_or_default();
            return match field {
                FieldName::Index(at) => match elements.get(*at as usize) {
                    Some(element) => Ok((*at, *element)),
                    None => {
                        self.diags.error(
                            Code::NO_FIELD,
                            span,
                            format!(
                                "no field `{}` on type `{}`: a tuple of {} has fields 0 to {}",
                                at,
                                self.shown(ty),
                                elements.len(),
                                elements.len().saturating_sub(1)
                            ),
                        );
                        Err(())
                    }
                },
                FieldName::Named(name) => {
                    self.diags.error(
                        Code::NO_FIELD,
                        span,
                        format!("no field `{name}` on type `{}`: a tuple's fields are its positions", self.shown(ty)),
                    );
                    Err(())
                }
            };
        }
        let Some((def, args)) = self.decompose(ty) else {
            self.diags.error(
                Code::NO_FIELD,
                span,
                format!("no field `{}` on type `{}`", field.describe(), self.shown(ty)),
            );
            return Err(());
        };
        let Some(adt) = self.adt(def) else { return Err(()) };
        if adt.kind != AdtKind::Struct {
            self.diags.error(
                Code::NO_FIELD,
                span,
                format!("no field `{}` on type `{}`", field.describe(), adt.name),
            );
            return Err(());
        }
        let Some(index) = adt.field_index(0, field) else {
            // rustc autoderefs a user `Deref` for a field it cannot find on the
            // wrapper; this build does not, so a field that is really out there
            // is refused by name rather than reported as E0609 on a program rustc
            // accepts. A name that exists nowhere keeps the E0609 it always had.
            if self.deref_chain(ty).into_iter().any(|target| self.field_reaches(target, field)) {
                refusal(self.diags, span, "a field access through a user `Deref`");
                return Err(());
            }
            self.diags.error(
                Code::NO_FIELD,
                span,
                format!("no field `{}` on type `{}`", field.describe(), adt.name),
            );
            return Err(());
        };
        if !self.field_readable(def, index) {
            self.diags.error(
                Code::PRIVATE_FIELD,
                span,
                format!("field `{}` of struct `{}` is private", field.describe(), adt.name),
            );
            return Err(());
        }
        let Some(llvm) = self.layout_index(def, 0, index) else { return Err(()) };
        let ty = self.res.subst_shape(&mut *self.store, adt.variants[0].fields[index as usize].ty, &args);
        Ok((llvm, ty))
    }

    /// Whether an expression names a place a reference or a write can start from.
    fn is_place(&self, expr: &ExprTree) -> bool {
        match &expr.kind {
            // `*b` is a place when what it dereferences is one.
            ExprKind::Unary(UnOp::Deref, inner) => self.is_place(inner),
            // A name this body does not declare but the body around it does is a
            // capture, and a capture is a place: `p.x` inside a closure reads a
            // field rather than moving the whole struct.
            ExprKind::Path(payload) if payload.segments.len() == 1 => {
                let segments = &payload.segments;
                self.lookup_local(&segments[0]).is_some() || self.captured_name(&segments[0])
            }
            // `tables::TABLE` names a constant materialised into this body, which
            // is a local of it.
            ExprKind::Path(payload) => {
                let PathExpr { segments, .. } = &**payload;
self.qualified_consts.iter().any(|(seen, _)| seen == segments)
            },
            ExprKind::Field(payload) => {
                let FieldExpr { base, .. } = &**payload;
self.is_place(base)
            },
            ExprKind::Unary(UnOp::Deref, inner) => self.is_place(inner),
            _ => false,
        }
    }

    /// Whether the enclosing body declares this name, which is what makes it a
    /// capture inside a closure.
    fn captured_name(&self, name: &str) -> bool {
        if self.in_const {
            return false;
        }
        self.closure
            .as_ref()
            .is_some_and(|closure| closure.outer.iter().any(|local| local.name == name))
    }

    /// A value moved inside a loop body is moved again on the next iteration:
    /// rustc's "use of moved value … in a previous iteration of this loop". Only a
    /// local declared before the loop can be carried across the back edge — one
    /// declared inside the body is fresh each time round.
    fn moved_across_back_edge(&mut self, before: &[bool], span: Span) -> Result<(), ()> {
        for (index, local) in self.locals.iter().enumerate().take(before.len()) {
            if local.moved && !before[index] {
                let name = local.name.clone();
                self.diags.error(
                    Code::USE_OF_MOVED,
                    span,
                    format!("use of moved value: `{name}`: the value is moved in a previous iteration of this loop"),
                );
                return Err(());
            }
        }
        Ok(())
    }

    fn move_flags(&self) -> Vec<bool> {
        self.locals.iter().map(|local| local.moved).collect()
    }

    fn restore_move_flags(&mut self, flags: &[bool]) {
        for (local, moved) in self.locals.iter_mut().zip(flags) {
            local.moved = *moved;
        }
    }

    /// The flags after one branch, merged into what the other branch left: a value
    /// moved on either path is moved after the join, and a value moved on neither
    /// is not.
    fn merge_move_flags(&mut self, flags: &[bool]) {
        for (local, moved) in self.locals.iter_mut().zip(flags) {
            local.moved = local.moved || *moved;
        }
    }

    fn init_flags(&self) -> Vec<bool> {
        self.locals.iter().map(|local| local.init).collect()
    }

    fn restore_init_flags(&mut self, flags: &[bool]) {
        for (local, init) in self.locals.iter_mut().zip(flags) {
            local.init = *init;
        }
    }

    /// Initialization joins the other way round from a move: a binding is
    /// initialized after a branch only when every path that reaches the join
    /// initialized it, so this is an `&&` and not an `||`.
    fn merge_init_flags(&mut self, flags: &[bool]) {
        for (local, init) in self.locals.iter_mut().zip(flags) {
            local.init = local.init && *init;
        }
    }

    /// The value a const parameter stands for in this body, read from the
    /// instantiation the body is checked at: `[v; N]`, `N as u64`, `while i < N`.
    /// `None` when the name is no const parameter of the item the body belongs to,
    /// and `None` when the instantiation left it unsupplied — which a body that
    /// reached here cannot have done, since a template's body is not checked.
    fn const_param_value(&self, name: &str) -> Option<u64> {
        let params = self.res.params(self.param_owner);
        let index = params.iter().position(|param| param.name == name && param.is_const)?;
        match self.subst.get(index) {
            Some(Ty::Const(value)) => Some(*value),
            _ => None,
        }
    }

    fn local_of(&mut self, name: &str, span: Span) -> Result<LocalId, ()> {
        match self.lookup_local(name) {
            Some(local) => Ok(local),
            // A name this body does not declare may belong to the body around it:
            // a closure captures it rather than failing to find it.
            None if self.capture(name, span).is_some() => Ok(self.locals.len() as LocalId - 1),
            None if self.suppressed => Err(()),
            None => {
                // A const parameter is a value only at the instantiation that
                // supplies it, and this build reads one where a type's length is
                // written rather than inside a body: `self.items[N - 1]` is the
                // wall this names, rather than pretending the name is a missing
                // binding.
                let params = self.res.params(self.param_owner).to_vec();
                if params.iter().any(|param| param.name == name && param.is_const) {
                    refusal(
                        self.diags,
                        span,
                        &format!("a body that reads the const parameter `{name}` as a value"),
                    );
                    return Err(());
                }
                if !self.ambiguous_name(name, Namespace::Value, span) {
                    self.diags.error(Code::NAME_NOT_FOUND, span, format!("cannot find value `{name}` in this scope"));
                }
                Err(())
            }
        }
    }

    fn check_block(&mut self, block: &BodyTree, expected: Option<Ty>, span: Span) -> Result<TBlock, ()> {
        // What a block that cannot complete does to a value does not reach the code
        // after it: `if c { return take(p); } p.x` uses `p` on the one path that
        // runs. The flags are restored at the end when the block diverges.
        let entry_moves = self.move_flags();
        let entry_inits = self.init_flags();
        let scope = self.next_scope;
        self.next_scope += 1;
        self.scopes.push(scope);
        // A block's `use` declarations are hoisted to the whole block, exactly as
        // rustc resolves them: their names are in scope above the statements that
        // write them, and out of scope below the block.
        let use_scope = self.block_uses(block, scope);
        self.use_scopes.push(use_scope);
        let mut diverged = false;
        let mut stmts = std::mem::take(&mut self.preset);
        stmts.reserve(block.stmts.len());
        for stmt in &block.stmts {
            if matches!(stmt.form, StmtForm::Use(_)) {
                continue;
            }
            let checked = match self.check_stmt(stmt) {
                Ok(checked) => checked,
                Err(()) => {
                    self.use_scopes.pop();
                    self.scopes.pop();
                    return Err(());
                }
            };
            if self.stmt_diverges(&checked) {
                diverged = true;
            }
            stmts.push(checked);
        }
        let tail = match &block.tail {
            None => None,
            Some(tail) => match self.check_expr(tail, expected) {
                Ok(tail) => Some(Box::new(tail)),
                Err(()) => {
                    self.use_scopes.pop();
                    self.scopes.pop();
                    return Err(());
                }
            },
        };
        self.use_scopes.pop();
        self.scopes.pop();
        // A `let x;` this block declared and nothing ever assigned has no type,
        // and rustc reports that where the binding was declared rather than where
        // a later use failed (E0282).
        let untyped: Vec<(String, Span)> = self
            .locals
            .iter()
            .filter(|local| local.untyped && local.scope == scope && !local.init)
            .map(|local| (local.name.clone(), local.span))
            .collect();
        for (name, span) in untyped {
            self.diags.error(
                Code::TYPE_ANNOTATIONS_NEEDED,
                span,
                format!("type annotations needed: `{name}` is declared without a type and never assigned one"),
            );
        }
        if tail.as_ref().is_some_and(|tail| self.expr_diverges(tail)) {
            diverged = true;
        }
        // A block whose statements diverge has the type `!`, which is rustc's rule
        // and what makes `fn f() -> i32 { return 1; }` type.
        let ty = match (diverged, &tail) {
            (true, _) => Ty::Never,
            (false, Some(tail)) => tail.ty,
            (false, None) => Ty::Unit,
        };
        // `expect` unifies `!` with the expected type, so the restore reads the
        // block's own divergence rather than the unified type: a `break` in a
        // statement position types `()` there and would otherwise keep the moves
        // of a path that never reaches the join.
        let ty = self.expect(span, ty, expected)?;
        if diverged {
            self.restore_move_flags(&entry_moves);
            self.restore_init_flags(&entry_inits);
        }
        Ok(TBlock { stmts, tail, ty, diverges: diverged })
    }

    /// Whether a checked statement cannot complete, read from its shape: the
    /// check's own type for a diverging expression is unified with the type the
    /// position expects, so only `Break`, `Continue`, `Return`, and the shapes
    /// built from them still say `!` after checking.
    fn stmt_diverges(&self, stmt: &TStmt) -> bool {
        match stmt {
            TStmt::Expr(expr) => self.expr_diverges(expr),
            TStmt::Let { init, .. } => init.as_ref().is_some_and(|init| self.expr_diverges(init)),
            // A `let`-`else` completes on the path where the pattern matched;
            // only its `else` clause fails to complete, and a statement's own
            // reachability is what the block around it turns on. So the statement
            // cannot complete only when its initialiser cannot, exactly as a plain
            // `let` cannot.
            TStmt::LetPat { init, .. } => self.expr_diverges(init),
        }
    }

    fn expr_diverges(&self, expr: &TExpr) -> bool {
        match &expr.kind {
            TExprKind::Return(_) | TExprKind::Break | TExprKind::Continue => true,
            TExprKind::Block(block) => block.diverges,
            TExprKind::If { then, otherwise, .. } => {
                then.diverges && otherwise.as_ref().is_some_and(|branch| self.expr_diverges(branch))
            }
            TExprKind::Match { arms, .. } => {
                !arms.is_empty() && arms.iter().all(|arm| self.expr_diverges(&arm.body))
            }
            _ => matches!(self.representative(expr.ty), Ty::Never),
        }
    }

    fn check_stmt(&mut self, stmt: &StmtTree) -> Result<TStmt, ()> {
        match &stmt.form {
            // A block's `use` is resolved when the block opens, so this is only
            // reachable from a body position this build does not read as a block.
            StmtForm::Use(_) => {
                self.diags.error(
                    Code::NOT_BUILT,
                    stmt.span,
                    "a `use` statement outside a block: this build resolves a block's imports when it opens".to_owned(),
                );
                Err(())
            }
            StmtForm::Let(payload) => {
                let LetStmt { name, mutable, ty, init, .. } = &**payload;
{
                let declared = match ty {
                    None => None,
                    Some(ty) => match self.ty_of(ty, stmt.span) {
                        Some(ty) => Some(ty),
                        None => return Err(()),
                    },
                };
                // `let x;` — the binding exists now and holds nothing; an
                // assignment in a later statement of the block (or of a branch
                // every path takes) is what fills it, and reading it before then
                // is E0381 at the read. With no annotation either, the type is the
                // first assignment's, exactly as rustc infers it.
                let Some(init) = init else {
                    let untyped = declared.is_none();
                    self.locals.push(LocalDecl {
                        name: name.clone(),
                        ty: declared.unwrap_or(Ty::Never),
                        mutable: *mutable,
                        param: false,
                        span: stmt.span,
                        scope: *self.scopes.last().unwrap_or(&0),
                        moved: false,
                        init: false,
                        assigned: false,
                        untyped,
                    });
                    return Ok(TStmt::Let { local: (self.locals.len() - 1) as LocalId, init: None });
                };
                let init = self.check_expr(init, declared)?;
                let ty = match declared {
                    Some(_) => init.ty,
                    None => match self.representative(init.ty) {
                        // A binding of a diverging initializer has no type to infer
                        // from; rustc requires an annotation there and so does this.
                        Ty::Never => {
                            refusal(
                                self.diags,
                                stmt.span,
                                "a `let` whose initializer diverges (`!`) without a type annotation",
                            );
                            return Err(());
                        }
                        other => other,
                    },
                };
                self.locals.push(LocalDecl {
                    name: name.clone(),
                    ty,
                    mutable: *mutable,
                    param: false,
                    span: stmt.span,
                    scope: *self.scopes.last().unwrap_or(&0),
                    moved: false,
                    init: true,
                    assigned: true,
                    untyped: false,
                });
                Ok(TStmt::Let { local: (self.locals.len() - 1) as LocalId, init: Some(init) })
            }
            }
            StmtForm::LetPat(payload) => {
                let LetPatStmt { pattern, init, otherwise } = &**payload;
{
                // `let _ = expr;` binds nothing, and rustc's wildcard moves
                // nothing either: the value a temporary holds is dropped where the
                // statement ends, and a *place* is left untouched and usable. The
                // move flags are put back so nothing is recorded as moved; MIR
                // decides what to emit for each of the two shapes.
                let wildcard = matches!(pattern, PatTree::Wild);
                let before = self.move_flags();
                let init = self.check_expr(init, None)?;
                if wildcard {
                    // A wildcard cannot fail, so its clause can never run — but
                    // rustc still requires it to diverge, and a block that
                    // completes is `E0308` here as it is there. The clause is
                    // checked and then dropped from the tree: nothing lowers code
                    // no path reaches.
                    if let Some(block) = otherwise {
                        let checked_block = self.check_expr(block, Some(Ty::Never))?;
                        if !self.expr_diverges(&checked_block) {
                            self.diags.error(
                                Code::TYPE_MISMATCH,
                                block.span,
                                format!(
                                    "`else` clause of `let...else` must diverge: expected `!`, found `{}`",
                                    self.shown(checked_block.ty)
                                ),
                            );
                            return Err(());
                        }
                    }
                    // A wildcard *over a place* reads nothing and moves nothing —
                    // rustc leaves the place usable — so the move flag that stands
                    // for reading a place is put back. A wildcard over a value
                    // keeps what the value's own evaluation moved: `let _ =
                    // take(p);` moves `p`, and this must not forget it.
                    if is_place_read(&init) {
                        self.restore_move_flags(&before);
                    }
                    return Ok(TStmt::LetPat { pattern: TPat::Wild, init, otherwise: None });
                }
                // The value is read once into one local and every binding is read
                // out of it, which is the shape a `match` has: re-evaluating the
                // initialiser per binding would run its side effects twice.
                let whole_ty = self.representative(init.ty);
                // `&arr` is typed as a slice, and the place it borrows still has
                // the array's type, so a pattern over it is as fixed as the
                // array's. `&v` borrows a vector and `&arr[..]` a range: neither
                // type fixes a length, and a zero-length array does.
                let known_len = match &init.kind {
                    TExprKind::MakeSlice { place, .. } => {
                        match self.place_ty(place).map(|ty| self.representative(ty)) {
                            Some(Ty::Array { len, .. }) => Some(len),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                // A reference is read through, as a `match`'s scrutinee is: rustc's
                // default binding mode derefs it, so `let E::A(x) = &e;` binds the
                // payload. A bare binding or wildcard is not: `let x = &e;` binds
                // the reference, which is a different type.
                let binds_the_reference = matches!(pattern, PatTree::Wild | PatTree::Binding { .. });
                let (pattern_ty, deref) = match self.pattern_pointee(whole_ty) {
                    Some(pointee) => (pointee, !binds_the_reference),
                    None => (whole_ty, false),
                };
                // The clause runs when the pattern did *not* match, so the names
                // that pattern binds are not in its scope: checking it before the
                // pattern is what gives it rustc's `E0425` rather than a read of a
                // local this path never initialised. Checked against `!`, which is
                // what the clause must be: a block that completes is rustc's
                // `E0308` here rather than an inference failure somewhere later.
                let otherwise = match otherwise {
                    Some(block) => Some((block.span, self.check_expr(block, Some(Ty::Never))?)),
                    None => None,
                };
                let scrutinee = self.locals.len() as LocalId;
                self.locals.push(LocalDecl {
                    name: "<scrutinee>".to_owned(),
                    ty: whole_ty,
                    mutable: false,
                    param: false,
                    span: stmt.span,
                    scope: *self.scopes.last().unwrap_or(&0),
                    moved: false,
                    init: true,
                    assigned: true,
                    untyped: false,
                });
                let checked = self.check_pattern(pattern, pattern_ty, whole_ty, scrutinee, deref, known_len)?;
                self.check_pattern_bindings_unique(&checked)?;
                // A payload that copies consumes nothing, so the place the
                // initialiser read is still there to read again — rustc binds
                // `E::A(x)` twice over and complains about neither. What the
                // pattern does move stays moved.
                if is_place_read(&init) && !self.pattern_moves(&checked) {
                    self.restore_move_flags(&before);
                }
                let otherwise = match otherwise {
                    None => {
                        // rustc's `E0005`: a `let` binds only a pattern that covers
                        // every value, and one that does not is a program that
                        // silently skips its own binding.
                        if !covers_every_value(self.res, &checked, pattern_ty) {
                            self.diags.error(
                                Code::REFUTABLE_LET,
                                stmt.span,
                                "refutable pattern in local binding: `let` bindings require an irrefutable pattern"
                                    .to_owned(),
                            );
                            return Err(());
                        }
                        None
                    }
                    Some((clause_span, checked_block)) => {
                        // rustc requires the `else` clause to diverge: a block that
                        // falls through would leave the binding unbound.
                        if !self.expr_diverges(&checked_block) {
                            self.diags.error(
                                Code::TYPE_MISMATCH,
                                clause_span,
                                format!(
                                    "`else` clause of `let...else` must diverge: expected `!`, found `{}`",
                                    self.shown(checked_block.ty)
                                ),
                            );
                            return Err(());
                        }
                        Some(checked_block)
                    }
                };
                Ok(TStmt::LetPat { pattern: checked, init, otherwise })
            }
            }
            StmtForm::Expr(expr) => Ok(TStmt::Expr(self.check_expr(expr, None)?)),
            StmtForm::Unsupported(what) => {
                refusal(self.diags, stmt.span, what);
                Err(())
            }
        }
    }

    /// One written argument at the slot the template declared for it: a type where
    /// the parameter is a type, and a value where it is a const parameter. The two
    /// slots are not interchangeable, so a spelling in the wrong one is refused by
    /// name rather than read as the other kind.
    fn arg_of(&mut self, arg: &TySrc, slot: &busty_resolve::GenericParam, owner: &str, span: Span) -> Option<Ty> {
        if slot.is_const {
            let value = match arg {
                TySrc::Const(value) => Some(Ty::Const(*value)),
                // A constant expression (`enc::<{ u128::MAX_STR_LEN - 16 }>` at
                // a call): folded against the constants registration read, the
                // way an array length is. By the time a body is checked every
                // constant of this crate is read, so a miss is a refusal.
                TySrc::ConstExpr(expr) => match busty_resolve::array_len_value(self.store, self.res, self.module, &expr.expr_tree()) {
                    busty_resolve::LenFold::Value(value) => Some(Ty::Const(value)),
                    busty_resolve::LenFold::Waiting => None,
                    busty_resolve::LenFold::Refused(_) => None,
                },
                // A bare name at a const slot is the parameter the item declares,
                // which the scope — not the spelling — says.
                TySrc::ConstParam(name) | TySrc::Named(name) => {
                    let params = self.res.params(self.param_owner).to_vec();
                    match params.iter().position(|param| &param.name == name) {
                        Some(index) if params[index].is_const => Some(Ty::ConstParam(index as u32)),
                        _ => None,
                    }
                }
                _ => None,
            };
            if value.is_none() {
                refusal(
                    self.diags,
                    span,
                    &format!(
                        "`{}` written where the const parameter `{}` of `{owner}` expects a value",
                        arg.describe(),
                        slot.name
                    ),
                );
            }
            return value;
        }
        if matches!(arg, TySrc::Const(_) | TySrc::ConstParam(_) | TySrc::ConstExpr(_)) {
            refusal(
                self.diags,
                span,
                &format!(
                    "{} written where the type parameter `{}` of `{owner}` expects a type",
                    arg.describe(),
                    slot.name
                ),
            );
            return None;
        }
        self.ty_of(arg, span)
    }

    fn ty_of(&mut self, ty: &TySrc, span: Span) -> Option<Ty> {
        match ty {
            // A constant is not a type: the one place a constant is written is an
            // argument slot a const parameter named, which the call path reads
            // before it lowers a type.
            TySrc::Const(value) => {
                refusal(self.diags, span, &format!("a constant written where a type is expected (`{value}`)"));
                None
            }
            TySrc::ConstExpr(_) => {
                refusal(self.diags, span, &format!("a constant written where a type is expected ({})", ty.describe()));
                None
            }
            TySrc::ConstParam(name) => {
                refusal(self.diags, span, &format!("the const parameter `{name}` used where a type is expected"));
                None
            }
            TySrc::Unit => Some(Ty::Unit),
            TySrc::Never => Some(Ty::Never),
            TySrc::Tuple(elements) => {
                let mut members = Vec::with_capacity(elements.len());
                for element in elements {
                    members.push(self.ty_of(element, span)?);
                }
                Some(Ty::Tuple(self.store.intern_tuple(&members)))
            }
            // `&str` is two words — a pointer and a length — and its own type, not
            // a reference to a sized pointee. `&mut str` has no write here.
            TySrc::Ref { mutable: false, of } if matches!(of.as_ref(), TySrc::Str) => Some(Ty::Str),
            TySrc::Ref { mutable: true, of } if matches!(of.as_ref(), TySrc::Str) => {
                refusal(self.diags, span, "a `&mut str`");
                None
            }
            TySrc::Int(int) => Some(Ty::Int(*int)),
            TySrc::Float(float) => Some(Ty::Float(*float)),
            TySrc::Bool => Some(Ty::Bool),
            TySrc::Char => Some(Ty::Char),
            // A bare `str` names this build's fat text type — the two-word
            // `{ptr, len}` a `&str` is — not an unsized `str` value: every
            // place a bare `str` can be *written* is a generic argument
            // (`Cow<str>`, `Vec<str>` by reference semantics) or behind a
            // reference, and the fat pair is the only layout either needs.
            // Refusing it here made `Cow<str>` unnameable even though its
            // value shape (tag, borrowed pair, owned `String`) is fully
            // laid out. A by-value `str` local still has no layout the
            // checker would accept downstream — `size_of` answers the fat
            // pair, which is what `Cow`'s field holds.
            TySrc::Str => Some(Ty::Str),
            TySrc::Named(name) if name == "Self" => match self.self_ty {
                Some(self_ty) => Some(self_ty),
                None => {
                    self.diags.error(
                        Code::SELF_OUTSIDE_IMPL,
                        span,
                        "can't use `Self` outside of an impl or trait",
                    );
                    None
                }
            },
            // `Self::Item` and `T::Item` in a body: an associated type. The
            // instantiation is known here — a body is checked as the clone it is —
            // so the binding is read rather than left as a projection.
            TySrc::Path(segments) if segments.len() == 2 && self.assoc_base(&segments[0]) => {
                self.assoc_type_in(&segments[0], &segments[1], span)
            }
            // `<T as Trait>::Item`: the trait is written, and the instantiation is
            // known here, so the binding is read rather than projected.
            TySrc::Qualified { self_ty: inner, trait_path, name } => {
                let base = self.ty_of(inner, span)?;
                let Some(trait_def) = self.res.trait_path(self.store, self.module, &trait_path.join("::")) else {
                    self.diags.error(
                        Code::TRAIT_NOT_FOUND,
                        span,
                        format!("cannot find trait `{}` in this scope", trait_path.join("::")),
                    );
                    return None;
                };
                self.assoc_binding_in(base, trait_def, name, span)
            }
            TySrc::Path(segments) => match self.type_path_of(segments, span) {
                Some(def) => Some(Ty::Adt(def)),
                None => None,
            },
            TySrc::Named(name) => {
                // A parameter of the item this body belongs to stands for the
                // instantiation's argument, which is what makes a generic body
                // check as the concrete program it becomes.
                if let Some(ty) = self.param_ty(name) {
                    return Some(ty);
                }
                match self.lookup_type(name) {
                    Some(def) => {
                        let expected = self.res.params(def).len();
                        if expected > 0 {
                            self.diags.error(
                                Code::GENERIC_ARGS,
                                span,
                                format!("missing generics for struct `{name}`: expected {expected} generic argument, found 0"),
                            );
                            return None;
                        }
                        Some(Ty::Adt(def))
                    }
                    // `Vec` is built in, and like rustc's it needs its element
                    // written: a bare `Vec` is a missing-generics error, not an
                    // unknown type.
                    None if name == "Vec" => {
                        self.diags.error(
                            Code::GENERIC_ARGS,
                            span,
                            "missing generics for struct `Vec`: expected 1 generic argument, found 0",
                        );
                        None
                    }
                    None if name == "Option" => {
                        self.diags.error(
                            Code::GENERIC_ARGS,
                            span,
                            "missing generics for enum `Option`: expected 1 generic argument, found 0",
                        );
                        None
                    }
                    // `Result` is the prelude's enum, and rustc's prelude puts the
                    // name in every crate's scope: a bare `Result` is a
                    // missing-generics error rather than an unknown type, and a
                    // crate that declares its own `Result` shadows it.
                    None if name == "Result" => {
                        self.diags.error(
                            Code::GENERIC_ARGS,
                            span,
                            "missing generics for enum `Result`: expected 2 generic arguments, found 0",
                        );
                        None
                    }
                    // `String` is the prelude's own type: rustc's prelude brings the
                    // name into every crate's scope, so a bare `String` is this
                    // compiler's heap string rather than an unknown name.
                    None if name == "String" => Some(Ty::String),
                    None => {
                        if !self.ambiguous_name(name, Namespace::Type, span) {
                            self.diags.error(
                                Code::TYPE_NOT_FOUND,
                                span,
                                format!("cannot find type `{name}` in this scope"),
                            );
                        }
                        None
                    }
                }
            }
            // `Box<T>` is a type of the language, not of a declared item: a `let`
            // annotation names it here, and a signature names it in registration.
            TySrc::App { name, args } if name == "Box" && matches!(args.as_slice(), [TySrc::Dyn(_)]) => {
                let Some(TySrc::Dyn(path)) = args.first() else { unreachable!("guarded above") };
                let def = self.dyn_trait_of(path, span)?;
                Some(Ty::Dyn { def, mutable: false, owned: true })
            }
            TySrc::App { name, args } if name == "Box" => {
                if args.len() != 1 {
                    self.diags.error(
                        Code::GENERIC_ARGS,
                        span,
                        format!("wrong number of generic arguments for `Box`: expected 1, found {}", args.len()),
                    );
                    return None;
                }
                let pointee = self.ty_of(&args[0], span)?;
                match pointee {
                    Ty::Param(_) | Ty::GenVar(_) | Ty::App(_) | Ty::AppRef { .. } | Ty::ParamRef { .. } | Ty::GenRef { .. } => {
                        refusal(self.diags, span, "a `Box` whose pointee is a generic argument (`Box<T>`)");
                        return None;
                    }
                    Ty::Unit => {
                        refusal(self.diags, span, "a `Box` of `()`");
                        return None;
                    }
                    Ty::Adt(def) if self.res.layout(def).is_some_and(|layout| layout.is_zst()) => {
                        refusal(self.diags, span, "a `Box` of a zero-sized type");
                        return None;
                    }
                    other => other,
                };
                Some(self.store.intern_box(pointee))
            }
            TySrc::App { name, args } => {
                // `Result<T, E>` is the prelude's enum, brought into a crate's
                // scope by the same rule that makes `Option` nameable: rustc's
                // prelude re-exports it. A crate declaring its own `Result` shadows
                // the name, exactly as it shadows a prelude name of rustc's.
                if name == "Result" && self.res.lookup_type(self.store, self.module, name).is_none() {
                    if args.len() != 2 {
                        self.diags.error(
                            Code::GENERIC_ARGS,
                            span,
                            format!("wrong number of type arguments for `Result`: expected 2, found {}", args.len()),
                        );
                        return None;
                    }
                    let path: Vec<String> = ["std", "result", "Result"].iter().map(|name| (*name).to_owned()).collect();
                    let Some(def) = self.try_type_path(&path, span) else {
                        self.diags.error(Code::TYPE_NOT_FOUND, span, "cannot find type `Result` in this scope");
                        return None;
                    };
                    let mut concrete = Vec::with_capacity(2);
                    for arg in args {
                        concrete.push(self.ty_of(arg, span)?);
                    }
                    return Some(Ty::Adt(self.res.instantiate(self.store, def, &concrete)?));
                }
                // `Vec<T>` is built in, beside the array and the slice: a crate
                // declaring its own `Vec` shadows it, exactly as it shadows a
                // prelude name of rustc's.
                if name == "Option" && self.res.lookup_type(self.store, self.module, name).is_none() {
                    if args.len() != 1 {
                        self.diags.error(
                            Code::GENERIC_ARGS,
                            span,
                            format!("wrong number of type arguments for `Option`: expected 1, found {}", args.len()),
                        );
                        return None;
                    }
                    let inner = self.ty_of(&args[0], span)?;
                    // `Option<&T>` is the shape `get` already returns: a tag
                    // beside the pointee's address (`Ty::OptRef`), which is
                    // what a one-word reference field holds — clap_lex's
                    // `Split { haystack: Option<&'s OsStr>, .. }` is the case.
                    // A fat reference (`&[T]`, `&str`) has no such shape here
                    // and keeps the refusal below.
                    if let Ty::Ref { def, mutable } = self.representative(inner) {
                        return Some(Ty::OptRef { elem: ElemTy::Adt(def), mutable });
                    }
                    if let Ty::PrimRef { elem, mutable } = self.representative(inner) {
                        return Some(Ty::OptRef { elem, mutable });
                    }
                    return match ElemTy::of(inner) {
                        Some(elem) => Some(Ty::Option { elem }),
                        None => {
                            // Named through the store: an element that is refused is
                            // still a type a reader has to recognise, and a trait
                            // object's name is the trait's, which only the store has.
                            let name = self.ty_text(inner);
                            refusal(
                                self.diags,
                                span,
                                &format!("an `Option` of `{name}` (an option's payload is a number, a bool, a struct or an enum)"),
                            );
                            None
                        }
                    };
                }
                if name == "Vec" && self.res.lookup_type(self.store, self.module, name).is_none() {
                    if args.len() != 1 {
                        self.diags.error(
                            Code::GENERIC_ARGS,
                            span,
                            format!("wrong number of type arguments for `Vec`: expected 1, found {}", args.len()),
                        );
                        return None;
                    }
                    let inner = self.ty_of(&args[0], span)?;
                    // A zero-sized element has no byte to point at, and `std`'s
                    // vector of one never allocates: its capacity is `usize::MAX`
                    // and no buffer exists. Rather than carry a second layout rule
                    // for it, the shape is refused by name.
                    if matches!(inner, Ty::Adt(def) if self.res.layout(def).is_some_and(|layout| layout.is_zst())) {
                        refusal(self.diags, span, "a vector of the zero-sized type");
                        return None;
                    }
                    // An element that owns a buffer needs its own glue to give it
                    // back — on `clear`, on `pop`, and when the vector is freed —
                    // and this build has no drop glue. Accepting the shape would
                    // leak one buffer per element, so it is refused by name until
                    // the element glue is real.
                    if matches!(inner, Ty::Adt(def) if self.adt_owns_a_buffer(def)) {
                        refusal(self.diags, span, "a vector of a type that owns a buffer (its elements would need drop glue this build does not have)");
                        return None;
                    }
                    return match ElemTy::of(inner) {
                        Some(elem) => Some(Ty::Vec { elem }),
                        None => {
                            let name = self.ty_text(inner);
                            refusal(
                                self.diags,
                                span,
                                &format!("a vector of `{name}` (a vector element is a number, a bool, a struct or an enum)"),
                            );
                            None
                        }
                    };
                }
                let Some(def) = self.lookup_type(name) else {
                    if !self.ambiguous_name(name, Namespace::Type, span) {
                        self.diags.error(
                            Code::TYPE_NOT_FOUND,
                            span,
                            format!("cannot find type `{name}` in this scope"),
                        );
                    }
                    return None;
                };
                let expected = self.res.params(def).len();
                if expected != args.len() {
                    self.diags.error(
                        Code::GENERIC_ARGS,
                        span,
                        format!(
                            "wrong number of type arguments for `{name}`: expected {expected}, found {}",
                            args.len()
                        ),
                    );
                    return None;
                }
                let slots = self.res.params(def).to_vec();
                let mut concrete = Vec::with_capacity(args.len());
                for (arg, slot) in args.iter().zip(&slots) {
                    concrete.push(self.arg_of(arg, slot, name, span)?);
                }
                self.instantiate_checked(def, &concrete, span).map(Ty::Adt)
            }
            // A trait object behind `&` or `&mut`: two words, and the same shape
            // however the things it points at differ.
            TySrc::Ref { mutable, of } if matches!(of.as_ref(), TySrc::Dyn(_)) => {
                let TySrc::Dyn(path) = of.as_ref() else { unreachable!("guarded above") };
                let def = self.dyn_trait_of(path, span)?;
                Some(Ty::Dyn { def, mutable: *mutable, owned: false })
            }
            // `dyn Trait` by value has no size, so it has no place.
            TySrc::Dyn(path) => {
                self.diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    span,
                    format!(
                        "the size for values of type `dyn {}` cannot be known at compilation time: it is only nameable behind `&`, `&mut` or `Box`",
                        path.join("::")
                    ),
                );
                None
            }
            // `&str` is the slice of bytes the string is: a pointer and a length
            // over UTF-8, which is the type `&[u8]` already has here.
            TySrc::Ref { mutable, of } if matches!(**of, TySrc::Str) => {
                Some(Ty::Slice { elem: ElemTy::Int(busty_store::IntTy::U8), mutable: *mutable })
            }
            TySrc::Ref { mutable, of } => match self.ty_of(of, span) {
                Some(Ty::Adt(def)) => Some(Ty::Ref { def, mutable: *mutable }),
                // A reference to a number, a `bool` or a `char`: the pointee's own
                // layout sizes it. It is what a slice's `get` hands back and what
                // `unwrap_or(&0)`'s default argument has.
                Some(other) => match ElemTy::of(other) {
                    Some(elem) if !elem.is_open() => Some(Ty::PrimRef { elem, mutable: *mutable }),
                    // `&Option<T>`: a builtin container borrowed, whose layout is
                    // known and whose name lives in the pointee row `Ty::RefTo`
                    // holds — the reference a `match` reads its pattern through.
                    // `&[T; N]`, `&Vec<T>`, `&String` are the same shape (one
                    // word over a named pointee), which is what a written
                    // `&mut [u8; 3]` annotation and a `try_into` target are.
                    _ if matches!(
                        other,
                        Ty::Option { .. } | Ty::Array { .. } | Ty::Vec { .. } | Ty::String | Ty::Slice { .. }
                    ) =>
                    {
                        Some(Ty::RefTo { pointee: self.store.intern_pointee(other), mutable: *mutable })
                    }
                    _ => {
                        refusal(
                            self.diags,
                            span,
                            &format!("a reference to `{}` (a reference here is to a struct, an enum, or a number)", self.shown(other)),
                        );
                        None
                    }
                },
                None => None,
            },
            TySrc::Ptr { mutable, of } => match self.ty_of(of, span) {
                // A fat pointer: `*const [T]` is the slice's own pair of words
                // and `*const str` the string's, so the pointee's type *is* the
                // pointer's type in this build — the same collapse `&[T]` makes.
                Some(Ty::Slice { elem, .. }) => Some(Ty::Slice { elem, mutable: *mutable }),
                Some(Ty::Str) => Some(Ty::Str),
                // A pointer to an array is thin and its pointee is the array:
                // the pointee-carried pointer a reference to the array is.
                Some(array @ Ty::Array { .. }) => Some(Ty::Ptr(self.store.intern_pointee(array))),
                Some(other) => match ElemTy::of(other) {
                    Some(elem) if !elem.is_open() => Some(Ty::RawPtr { elem, mutable: *mutable }),
                    _ => {
                        refusal(
                            self.diags,
                            span,
                            &format!("a raw pointer to `{}` (a raw pointer here is to a number, a bool, a struct or an enum)", self.shown(other)),
                        );
                        None
                    }
                },
                None => None,
            },
            TySrc::Array { elem, len } => {
                let inner = self.ty_of(elem, span)?;
                let len = self.array_len_of(len, span)?;
                // An annotation is a place a length is written, beside a repeat, a
                // literal and a type, and it is checked where it is read.
                let elements = len.saturating_mul(self.laid_out_elements(inner).max(1));
                if elements > busty_store::MAX_ARRAY_LEN {
                    refusal(
                        self.diags,
                        span,
                        &format!(
                            "an annotated array holding {} elements in total (more than the {} this backend lays out)",
                            elements,
                            busty_store::MAX_ARRAY_LEN
                        ),
                    );
                    return None;
                }
                match ElemTy::of(inner) {
                    Some(elem) => Some(Ty::Array { elem, len }),
                    None => {
                        let name = self.ty_text(inner);
                        refusal(self.diags, span, &format!("an array of `{name}` (an array element is a number, a bool, a struct or an enum)"));
                        None
                    }
                }
            }
            TySrc::Slice { mutable, of } => {
                let inner = self.ty_of(of, span)?;
                match ElemTy::of(inner) {
                    Some(elem) => Some(Ty::Slice { elem, mutable: *mutable }),
                    None => {
                        let name = self.ty_text(inner);
                        refusal(self.diags, span, &format!("a slice of `{name}` (a slice element is a number, a bool, a struct or an enum)"));
                        None
                    }
                }
            }
            // `fn(A) -> B`: a function pointer's signature, interned so two equal
            // signatures are one type. A parameter inside one is the instantiation's
            // argument, which `ty_of` reads like any other type.
            TySrc::Fn { params, ret } => {
                let mut sig = FnSig { params: Vec::with_capacity(params.len()), ret: Ty::Unit };
                for param in params {
                    sig.params.push(self.ty_of(param, span)?);
                }
                sig.ret = self.ty_of(ret, span)?;
                Some(Ty::FnPtr(self.store.intern_fn_ptr(sig)))
            }
            TySrc::Unsupported(text) => {
                refusal(self.diags, span, &format!("a binding declared with {text}"));
                None
            }
        }
    }


    /// rustc's phrasing for an arithmetic operand error, which differs per
    /// operator: `add X to Y`, `subtract X from Y`, `multiply X by Y`,
    /// `divide X by Y`, `calculate the remainder of X divided by Y`.
    fn arithmetic_message(&self, op: BinOp, left: Ty, right: Ty) -> String {
        let left = self.shown(left);
        let right = self.shown(right);
        match op {
            BinOp::Add => format!("cannot add `{right}` to `{left}`"),
            BinOp::Sub => format!("cannot subtract `{right}` from `{left}`"),
            BinOp::Mul => format!("cannot multiply `{left}` by `{right}`"),
            BinOp::Div => format!("cannot divide `{left}` by `{right}`"),
            BinOp::Rem => format!("cannot calculate the remainder of `{left}` divided by `{right}`"),
            _ => format!("binary operation `{}` cannot be applied to type `{left}`", op.symbol()),
        }
    }

    /// Whether a pair of operand types is compared by an impl this build calls,
    /// rather than by an instruction.
    fn comparable_by_impl(&self, left: Ty, right: Ty) -> bool {
        let left = self.representative(left);
        let right = self.representative(right);
        match (left, right) {
            (Ty::Str, Ty::Str) => true,
            (Ty::Adt(a), Ty::Adt(b)) => a == b,
            // Both sides behind a reference, which is what an enum's payload has
            // after a match through `&self`. `T == &T` is rustc's E0308 and is not
            // this path's business.
            (Ty::Ref { def: a, .. }, Ty::Ref { def: b, .. }) => a == b,
            // An applied type (`Wrap<i64>` still open at the comparison) reads
            // as its template with its arguments, the instance def's shape:
            // comparable exactly when both sides name the same instantiation.
            _ => match (self.comparison_shape(left), self.comparison_shape(right)) {
                (Some((ldef, largs)), Some((rdef, rargs))) => {
                    ldef == rdef
                        && largs.len() == rargs.len()
                        && largs.iter().zip(rargs.iter()).all(|(a, b)| self.representative(*a) == self.representative(*b))
                }
                _ => false,
            },
        }
    }

    /// The (template, arguments) a comparison operand's type names, through a
    /// reference if it stands behind one: `Wrap<i64>`, its instance def and
    /// `&Wrap<…>` are one shape to a comparison.
    fn comparison_shape(&self, ty: Ty) -> Option<(DefId, Vec<Ty>)> {
        let stripped = match self.representative(ty) {
            Ty::Ref { def, .. } => Ty::Adt(def),
            Ty::AppRef { app, .. } => Ty::App(app),
            other => other,
        };
        self.res.decompose(stripped)
    }

    /// A comparison whose answer is a trait impl rather than an instruction:
    /// rustc's `a == b` on a struct is `PartialEq::eq(&a, &b)`, and `a < b` is
    /// `PartialOrd::lt(&a, &b)` — the methods a `#[derive]` writes, borrowed
    /// rather than read so a comparison does not move what it looks at.
    ///
    /// `None` when this is not that shape, so the numeric and `bool` operands
    /// keep their own answers and their own diagnostics.
    fn comparison_call(
        &mut self,
        op: BinOp,
        left: ComparisonOperand,
        right: ComparisonOperand,
        span: Span,
    ) -> Option<Result<(Ty, TExprKind), ()>> {
        let left_ty = self.representative(left.ty());
        let right_ty = self.representative(right.ty());
        if matches!(left_ty, Ty::Tuple(_)) || matches!(right_ty, Ty::Tuple(_)) {
            return self.tuple_comparison(op, left, right, span);
        }
        if !self.comparable_by_impl(left_ty, right_ty) {
            return None;
        }
        // A `&str` comparison is one kernel-free byte walk, `memcmp`'s answer
        // under a length check: rustc's `PartialEq<str>`.
        if matches!((left_ty, right_ty), (Ty::Str, Ty::Str)) {
            return match op {
                BinOp::Eq | BinOp::Ne => {
                    let equal = TExpr {
                        ty: Ty::Bool,
                        span,
                        kind: TExprKind::Intrinsic {
                            id: busty_resolve::Intrinsic::StrEq,
                            receiver: None,
                            args: vec![left.value(Ty::Str, span), right.value(Ty::Str, span)],
                        },
                    };
                    let kind = match op {
                        BinOp::Ne => TExprKind::Binary(
                            BinOp::Eq,
                            Box::new(equal),
                            Box::new(TExpr { ty: Ty::Bool, span, kind: TExprKind::Bool(false) }),
                        ),
                        _ => equal.kind,
                    };
                    Some(Ok((Ty::Bool, kind)))
                }
                // An ordering is the order two strings stand in, decided by
                // `memcmp` over the shorter of them and then by length — rustc's
                // `str`, which compares bytes. The intrinsic answers `-1`, `0` or
                // `1`, so the operator is the same integer comparison the machine
                // would make, against zero.
                _ => {
                    let order = TExpr {
                        ty: Ty::Int(IntTy::I64),
                        span,
                        kind: TExprKind::Intrinsic {
                            id: busty_resolve::Intrinsic::StrCmp,
                            receiver: None,
                            args: vec![left.value(Ty::Str, span), right.value(Ty::Str, span)],
                        },
                    };
                    let zero = TExpr { ty: Ty::Int(IntTy::I64), span, kind: TExprKind::Int(0) };
                    Some(Ok((Ty::Bool, TExprKind::Binary(op, Box::new(order), Box::new(zero)))))
                }
            };
        }
        // The subject the impl is looked up on and the reference the operands
        // are borrowed as: the left side's own shape, so an applied type
        // (`Wrap<i64>` open at the comparison) keeps its arguments into the
        // lookup and the borrow, where the instance def alone would lose the
        // template its generic impl is keyed on.
        let (subject, borrowed) = match (left_ty, right_ty) {
            (Ty::Adt(a), Ty::Adt(b)) if a == b => (Ty::Adt(a), Ty::Ref { def: a, mutable: false }),
            (Ty::Adt(a), Ty::Ref { def, .. }) if a == def => (Ty::Adt(a), Ty::Ref { def: a, mutable: false }),
            (Ty::Ref { def, .. }, Ty::Adt(a)) if a == def => (Ty::Adt(a), Ty::Ref { def: a, mutable: false }),
            (Ty::Ref { def: a, .. }, Ty::Ref { def: b, .. }) if a == b => {
                (Ty::Adt(a), Ty::Ref { def: a, mutable: false })
            }
            _ => {
                let (ldef, largs) = self.comparison_shape(left_ty)?;
                let (rdef, rargs) = self.comparison_shape(right_ty)?;
                if ldef != rdef
                    || largs.len() != rargs.len()
                    || largs.iter().zip(rargs.iter()).any(|(x, y)| self.representative(*x) != self.representative(*y))
                {
                    return None;
                }
                let stripped = match left_ty {
                    Ty::Ref { def, .. } => Ty::Adt(def),
                    Ty::AppRef { app, .. } => Ty::App(app),
                    other => other,
                };
                let borrowed = match stripped {
                    Ty::Adt(def) => Ty::Ref { def, mutable: false },
                    Ty::App(app) => Ty::AppRef { app, mutable: false },
                    _ => return None,
                };
                (stripped, borrowed)
            }
        };
        let method = match op {
            BinOp::Eq | BinOp::Ne => "eq",
            BinOp::Lt => "lt",
            BinOp::Le => "le",
            BinOp::Gt => "gt",
            BinOp::Ge => "ge",
            _ => return None,
        };
        // The method is the *trait's*, not any method of that name: an inherent
        // `fn eq` and a crate's own `trait Mine { fn eq }` are different functions,
        // and rustc's `a == b` calls `PartialEq::eq` or nothing.
        let trait_name = match matches!(op, BinOp::Eq | BinOp::Ne) {
            true => "PartialEq",
            false => "PartialOrd",
        };
        let found = self
            .res
            .builtin_trait_def(trait_name)
            .and_then(|trait_def| self.res.impl_method(subject, trait_def, method))
            .and_then(|(callee, inst)| self.res.method_by_def(callee).map(|row| (row.clone(), inst)));
        let Some((found, inst)) = found else {
            // No impl to call: rustc's operator-trait code, the same one the
            // numeric path gives an operand that has no operator.
            self.diags.error(
                Code::BAD_OPERATOR_OPERAND,
                span,
                format!(
                    "binary operation `{}` cannot be applied to type `{}`: it has no `{}` impl",
                    op.symbol(),
                    self.shown(subject),
                    if matches!(op, BinOp::Eq | BinOp::Ne) { "PartialEq" } else { "PartialOrd" }
                ),
            );
            return Some(Err(()));
        };
        let shape = self.shape_of_sig(&found.sig, &inst);
        let receiver = left.reference(borrowed, span);
        let argument = right.reference(borrowed, span);
        let checked = match self.coerce(span, shape.params.get(1).copied().unwrap_or(borrowed), argument) {
            Ok(checked) => checked,
            Err(()) => return Some(Err(())),
        };
        let call = TExpr {
            ty: shape.ret,
            span,
            kind: TExprKind::MethodCall {
                callee: found.def,
                inst,
                receiver: Box::new(receiver),
                autoref: None,
                args: vec![checked],
            },
        };
        let kind = match op {
            BinOp::Ne => TExprKind::Binary(
                BinOp::Eq,
                Box::new(call),
                Box::new(TExpr { ty: Ty::Bool, span, kind: TExprKind::Bool(false) }),
            ),
            _ => call.kind,
        };
        Some(Ok((Ty::Bool, kind)))
    }

    /// A comparison of two places: neither is read, so comparing two structs moves
    /// neither — which is what rustc's `==` does and what leaves a value usable
    /// after a comparison.
    ///
    /// `None` when either side is not a place; the operands below then check both
    /// as values and put them back the way they were.
    /// A comparison borrows its operands (`PartialEq::eq(&self, &other)`), so a
    /// place one side read as a value is put back the way it was: `x == 2` does
    /// not move `x`, which is what rustc's `==` does. What the operand's own
    /// subexpressions moved stands, because those are reads rustc makes too.
    fn restore_read_operands(&mut self, operands: [&TExpr; 2], saved: Option<&[bool]>) {
        let Some(saved) = saved else { return };
        for operand in operands {
            let local = match &operand.kind {
                TExprKind::Read { place } | TExprKind::Borrow { place, .. } => place.local,
                TExprKind::Local(local) => *local,
                _ => continue,
            };
            if let Some(flag) = saved.get(local as usize) {
                self.locals[local as usize].moved = *flag;
            }
        }
    }

    fn place_comparison(
        &mut self,
        op: BinOp,
        left: &ExprTree,
        right: &ExprTree,
        span: Span,
    ) -> Option<Result<(Ty, TExprKind), ()>> {
        if !self.is_place(left) || !self.is_place(right) {
            return None;
        }
        // A place this layer can borrow is one the comparison uses; one it cannot —
        // the dereference of a primitive reference, `*a` on an `&u8` — is a *read*
        // of each side instead, which is the value path below. The probe is
        // speculative, so a place refused here takes its diagnostic back with it
        // rather than leaving a refusal about a dereference on a comparison.
        let mark = self.diags.checkpoint();
        let (left_place, left_ty) = match self.check_place(left) {
            Ok(found) => found,
            Err(()) => {
                self.diags.rewind(mark);
                return None;
            }
        };
        let (right_place, right_ty) = match self.check_place(right) {
            Ok(found) => found,
            Err(()) => {
                self.diags.rewind(mark);
                return None;
            }
        };
        self.comparison_call(
            op,
            ComparisonOperand::Place(left_place, left_ty),
            ComparisonOperand::Place(right_place, right_ty),
            span,
        )
    }


    /// The parts one formatting argument becomes. A tuple is several: its
    /// parentheses and one part per element, which is what rustc's builtin
    /// `Debug` for a tuple writes.
    fn fmt_parts(&mut self, arg: TExpr, ty: Ty, debug: bool, span: Span) -> Result<Vec<TFmtPart>, ()> {
        let builtins = self.res.builtins.clone();
        let mut out: Vec<TFmtPart> = Vec::new();
    // A reference formats as its pointee (`&&str` is a `&str`): read through
    // it and format the value, the way rustc's `Display for &T` forwards.
    let derefed = match ty {
        Ty::PrimRef { elem, .. } => Some((elem.ty(), true)),
        Ty::Ref { def, .. } => Some((Ty::Adt(def), false)),
        Ty::AppRef { app, .. } => Some((Ty::App(app), false)),
        Ty::RefTo { pointee, .. } => self.store.pointee_of(pointee).map(|t| (t, false)),
        _ => None,
    };
    if let Some((pointee_ty, _)) = derefed {
        let inner = TExpr { ty: pointee_ty, span, kind: TExprKind::Deref(Box::new(arg)) };
        // `&&str`'s pointee is `&str` (`Ty::Str`): Deref of a `&str` value is
        // the text itself, which formats as `Str`/`StrDebug` below via the
        // recursive call on the pointee type.
        if pointee_ty == Ty::Str {
            let part = match debug {
                true => TFmtPart::StrDebug(Box::new(inner)),
                false => TFmtPart::Str(Box::new(inner)),
            };
            out.push(part);
            return Ok(out);
        }
        return self.fmt_parts(inner, pointee_ty, debug, span);
    }
    let part = match ty {
        // A tuple's `{:?}` is its elements between parentheses, which is rustc's
        // builtin `Debug` for a tuple.
        Ty::Tuple(index) if debug => {
            return self.tuple_fmt_parts(index, arg, span);
        }
        // `()` is its own value and has no bits: rustc prints it as `()`, and a
        // tuple of unit elements is written by the same literal.
        Ty::Unit => TFmtPart::Lit("()".to_owned()),
        Ty::Int(int) => TFmtPart::Int { expr: Box::new(arg), unsigned: !int.signed() },
        Ty::Bool => TFmtPart::Bool(Box::new(arg)),
        Ty::Float(_) => TFmtPart::Float { expr: Box::new(arg), debug },
        Ty::FloatVar(_) => {
            self.unify(arg.ty, Ty::Float(FloatTy::F64));
            TFmtPart::Float { expr: Box::new(arg), debug }
        }
        Ty::IntVar(_) => {
            // An unsuffixed literal in a display position is
            // an integer: `println!("{}", 1)` prints `1`.
            let int = self.fresh_var(false);
            self.unify(arg.ty, int);
            TFmtPart::Int { expr: Box::new(arg), unsigned: false }
        }
        Ty::Slice { elem: ElemTy::Int(IntTy::U8), .. } => match debug {
            true => TFmtPart::StrDebug(Box::new(arg)),
            false => TFmtPart::Str(Box::new(arg)),
        },
        // A `&str` is the same two words a `&[u8]` slice is —
        // a pointer and a length — so a formatter writes it
        // through the same leaves rather than a second one.
        Ty::Str => match debug {
            true => TFmtPart::StrDebug(Box::new(arg)),
            false => TFmtPart::Str(Box::new(arg)),
        },
        Ty::Adt(def) if Some(def) == builtins.string => {
            TFmtPart::StringValue { expr: Box::new(arg), debug }
        }
        // `Cow<str>`'s `Display` is its view's: `Cow::Borrowed(s)` prints `s`,
        // `Cow::Owned(s)` prints `s`'s text. The view is a `CowView` value,
        // shaped exactly like the `&str` it answers, so format that.
        Ty::Adt(def) if !debug && builtins.cow.is_some_and(|cow| self.res.decompose(Ty::Adt(def)).is_some_and(|(template, args)| template == cow && args.len() == 1 && self.representative(args[0]) == Ty::Str)) => {
            let view = TExpr { ty: Ty::Str, span: arg.span, kind: TExprKind::CowView { value: Box::new(arg) } };
            TFmtPart::Str(Box::new(view))
        }
        Ty::App(app) if !debug && builtins.cow.is_some_and(|cow| self.res.decompose(Ty::App(app)).is_some_and(|(template, args)| template == cow && args.len() == 1 && self.representative(args[0]) == Ty::Str)) => {
            let view = TExpr { ty: Ty::Str, span: arg.span, kind: TExprKind::CowView { value: Box::new(arg) } };
            TFmtPart::Str(Box::new(view))
        }
        // This build's `String` writes its bytes straight
        // into the sink: a `String` is a `&str` with a
        // buffer, so `{}` and `{:?}` reach the same leaves a
        // `&str` does. The argument is read, never moved,
        // which is what `check_format_arg` already arranged.
        Ty::String => TFmtPart::OwnedStr { expr: Box::new(arg), debug },
        // A trait object: the method is a slot in the table
        // the value carries, and which slot is the declaring
        // trait's — a `dyn Error` has `Error`'s methods and
        // `Display`'s in one table, and only `Display::fmt`
        // is a formatter's.
        // A trait object: the method is a slot in the table
        // the value carries, and which slot is the declaring
        // trait's — a `dyn Error` has `Error`'s methods and
        // `Display`'s in one table, and only `Display::fmt`
        // is a formatter's.
        Ty::Dyn { def: object, .. } => {
            let trait_def = match debug {
                true => builtins.debug,
                false => builtins.display,
            };
            let Some(trait_def) = trait_def else {
                refusal(self.diags, span, "a formatting trait, in a crate built without its `core::fmt` floor");
                return Err(());
            };
            let Some((slot, index)) = self.res.vtable_slot_of(object, trait_def, "fmt") else {
                let trait_name = match debug { true => "Debug", false => "Display" };
                self.diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    arg.span,
                    format!(
                        "`dyn {}` doesn't implement `{trait_name}`",
                        self.res.trait_name(self.store, object)
                    ),
                );
                return Err(());
            };
            let Some(method) = self.res.trait_method(trait_def, index).cloned() else {
                refusal(self.diags, arg.span, "a trait object formatted with no `fmt` to dispatch");
                return Err(());
            };
            let sig = self.store.intern_fn_ptr(FnSig { params: method.params.clone(), ret: method.ret });
            TFmtPart::Dyn { slot, sig, expr: Box::new(arg), ret: method.ret }
        }
        // `Result`/`Option` Debug is rustc's builtin shape — `Ok(v)`, `Err(e)`,
        // `Some(v)`, `None` — written as one part MIR expands over the payload,
        // the way a tuple's Debug is expanded here. Display on either falls
        // through to the trait lookup below and is refused there.
        Ty::Adt(def) if debug && self.store.prelude.is_some_and(|prelude| self.res.decompose(Ty::Adt(def)).is_some_and(|(template, args)| template == prelude.result && args.len() == 2)) => {
            let Some((_, args)) = self.res.decompose(Ty::Adt(def)) else { return Err(()) };
            // An open width in an instantiated argument (`Result<i64, `{intvar}`>`
            // from a literal error) settles to the argument's own fallback
            // here, where the payload type is read for MIR: the row in the
            // store still names the variable, and MIR cannot lower it.
            let settle = |checker: &mut Self, ty: Ty| match checker.representative(ty) {
                Ty::IntVar(_) => Ty::Int(IntTy::I32),
                Ty::FloatVar(_) => Ty::Float(FloatTy::F64),
                other => other,
            };
            let ok_ty = settle(self, args[0]);
            let err_ty = settle(self, args[1]);
            return Ok(vec![TFmtPart::ResultDbg { expr: Box::new(arg), ok_ty, err_ty }]);
        }
        Ty::App(app) if debug && self.store.prelude.is_some_and(|prelude| self.res.decompose(Ty::App(app)).is_some_and(|(template, args)| template == prelude.result && args.len() == 2)) => {
            let Some((_, args)) = self.res.decompose(Ty::App(app)) else { return Err(()) };
            let settle = |checker: &mut Self, ty: Ty| match checker.representative(ty) {
                Ty::IntVar(_) => Ty::Int(IntTy::I32),
                Ty::FloatVar(_) => Ty::Float(FloatTy::F64),
                other => other,
            };
            let ok_ty = settle(self, args[0]);
            let err_ty = settle(self, args[1]);
            return Ok(vec![TFmtPart::ResultDbg { expr: Box::new(arg), ok_ty, err_ty }]);
        }
        Ty::Option { elem } if debug => {
            let elem = match elem {
                ElemTy::IntVar(i) => {
                    let bound = self.vars.get(i as usize).and_then(|cell| cell.bound);
                    match bound {
                        Some(Ty::Int(int)) => ElemTy::Int(int),
                        _ => elem,
                    }
                }
                other => other,
            };
            return Ok(vec![TFmtPart::OptionDbg { expr: Box::new(arg), elem }]);
        }
        // `Vec<T>` Debug: `[a, b, c]` with each element through Debug. Display
        // on a `Vec` has no rustc meaning and falls through to the refusal.
        Ty::Vec { elem } if debug => {
            return Ok(vec![TFmtPart::VecDbg { expr: Box::new(arg), elem }]);
        }
        Ty::RawPtr { .. } if debug => TFmtPart::Ptr(Box::new(arg)),
        // `Option<&T>` — what `get` answers: `Some(&v)`'s Debug is the
        // payload's own, read through the pointer.
        Ty::OptRef { elem, .. } if debug => {
            return Ok(vec![TFmtPart::OptionDbg { expr: Box::new(arg), elem }]);
        }
        Ty::Adt(def) => {
            let trait_def = match debug {
                true => builtins.debug,
                false => builtins.display,
            };
            let Some(trait_def) = trait_def else {
                refusal(self.diags, span, "a formatting trait, in a crate built without its `core::fmt` floor");
                return Err(());
            };
            let ret = self
                .res
                .trait_of(trait_def)
                .and_then(|decl| decl.methods.iter().find(|method| method.name == "fmt"))
                .map(|method| method.ret)
                .unwrap_or(Ty::Unit);
            match self.res.impl_method(ty, trait_def, "fmt") {
                Some((callee, inst)) => {
                    TFmtPart::Call { callee, inst, expr: Box::new(arg), ret }
                }
                None => {
                    let trait_name = match debug { true => "Debug", false => "Display" };
                    self.diags.error(
                        Code::TRAIT_NOT_IMPLEMENTED,
                        arg.span,
                        format!(
                            "`{}` doesn't implement `{trait_name}`: the type needs an `impl {trait_name}` before it can be formatted with {} in this build",
                            self.res.type_kind_name(Ty::Adt(def)),
                            if debug { "{:?}" } else { "{}" }
                        ),
                    );
                    return Err(());
                }
            }
        }
        // A `char` displays through the floor's `impl Display for char`, the
        // same trait lookup an ADT takes. Its `Debug` (quoted, escaped) has
        // no leaf here and keeps the refusal below.
        Ty::Char if !debug => {
            let Some(trait_def) = builtins.display else {
                refusal(self.diags, span, "a formatting trait, in a crate built without its `core::fmt` floor");
                return Err(());
            };
            let ret = self
                .res
                .trait_of(trait_def)
                .and_then(|decl| decl.methods.iter().find(|method| method.name == "fmt"))
                .map(|method| method.ret)
                .unwrap_or(Ty::Unit);
            match self.res.impl_method(ty, trait_def, "fmt") {
                Some((callee, inst)) => TFmtPart::Call { callee, inst, expr: Box::new(arg), ret },
                None => {
                    self.diags.error(
                        Code::TRAIT_NOT_IMPLEMENTED,
                        arg.span,
                        format!(
                            "`char` doesn't implement `Display`: the type needs an `impl Display` before it can be formatted with {{}} in this build"
                        ),
                    );
                    return Err(());
                }
            }
        }
        // An applied type (`Wrap<i64>` still open at the format) formats
        // through its template's impl exactly as the instance def does: the
        // lookup is the same question `impl_method` answers for both shapes.
        Ty::App(_) => {
            let trait_def = match debug {
                true => builtins.debug,
                false => builtins.display,
            };
            let Some(trait_def) = trait_def else {
                refusal(self.diags, span, "a formatting trait, in a crate built without its `core::fmt` floor");
                return Err(());
            };
            let ret = self
                .res
                .trait_of(trait_def)
                .and_then(|decl| decl.methods.iter().find(|method| method.name == "fmt"))
                .map(|method| method.ret)
                .unwrap_or(Ty::Unit);
            match self.res.impl_method(ty, trait_def, "fmt") {
                Some((callee, inst)) => TFmtPart::Call { callee, inst, expr: Box::new(arg), ret },
                None => {
                    let trait_name = match debug { true => "Debug", false => "Display" };
                    self.diags.error(
                        Code::TRAIT_NOT_IMPLEMENTED,
                        arg.span,
                        format!(
                            "`{}` doesn't implement `{trait_name}`: the type needs an `impl {trait_name}` before it can be formatted with {} in this build",
                            self.res.type_kind_name(ty),
                            if debug { "{:?}" } else { "{}" }
                        ),
                    );
                    return Err(());
                }
            }
        }
        other => {
            let trait_name = match debug { true => "Debug", false => "Display" };
            let name = self.ty_text(other);
            refusal(
                self.diags,
                arg.span,
                &format!(
                    "formatting a `{name}` with `{trait_name}` (this build formats integers, `bool`, string slices and types that implement `{trait_name}`)",
                ),
            );
            return Err(());
        }
    };
    out.push(part);
        Ok(out)
    }

    /// `{:?}` on a tuple: `(`, the elements' own debug writes separated by `, `,
    /// and `)`. A one-element tuple keeps its trailing comma, as rustc prints it.
    fn tuple_fmt_parts(&mut self, index: u32, arg: TExpr, span: Span) -> Result<Vec<TFmtPart>, ()> {
        let members = self.store.tuple_of(index).map(|row| row.to_vec()).unwrap_or_default();
        let mut out = vec![TFmtPart::Lit("(".to_owned())];
        for (at, member) in members.iter().enumerate() {
            if at > 0 {
                out.push(TFmtPart::Lit(", ".to_owned()));
            }
            // Each element is read out of the tuple value: the base is a value, so
            // the read materialises it into a temporary of its own.
            let element = TExpr {
                ty: *member,
                span,
                kind: TExprKind::ReadField { base: Box::new(arg.clone()), deref: false, index: at as u32 },
            };
            out.extend(self.fmt_parts(element, *member, true, span)?);
        }
        if members.len() == 1 {
            out.push(TFmtPart::Lit(",".to_owned()));
        }
        out.push(TFmtPart::Lit(")".to_owned()));
        Ok(out)
    }

    /// `a == b` on two tuples: rustc's builtin `PartialEq` compares the fields in
    /// declaration order and stops at the first difference, which is the `&&` this
    /// builds. Each side is read once into a slot of its own unless it is already
    /// a place, so a call on either side runs exactly once.
    ///
    /// An ordering of two tuples is rustc's `PartialOrd`, and this build does not
    /// lower one: refused by name rather than answered with an equality.
    fn tuple_comparison(
        &mut self,
        op: BinOp,
        left: ComparisonOperand,
        right: ComparisonOperand,
        span: Span,
    ) -> Option<Result<(Ty, TExprKind), ()>> {
        let left_ty = self.representative(left.ty());
        let right_ty = self.representative(right.ty());
        let (Ty::Tuple(a), Ty::Tuple(b)) = (left_ty, right_ty) else { return None };
        if a != b {
            return None;
        }
        if !matches!(op, BinOp::Eq | BinOp::Ne) {
            refusal(self.diags, span, "an ordering comparison (`<`, `<=`, `>`, `>=`) between two tuples");
            return Some(Err(()));
        }
        let members = self.store.tuple_of(a).map(|row| row.to_vec()).unwrap_or_default();
        let mut stmts = Vec::new();
        let left_place = self.materialise_operand(left, left_ty, span, &mut stmts);
        let right_place = self.materialise_operand(right, right_ty, span, &mut stmts);
        let mut combined: Option<TExpr> = None;
        for (at, member) in members.iter().enumerate() {
            let pair = |place: &TPlace| TExpr {
                ty: *member,
                span,
                kind: TExprKind::Read {
                    place: TPlace {
                        local: place.local,
                        projections: [place.projections.clone(), vec![TProjection::Field(at as u32)]].concat(),
                    },
                },
            };
            let one = match self.element_eq(*member, left_place.clone(), right_place.clone(), at as u32, span) {
                Ok(one) => one,
                Err(()) => return Some(Err(())),
            };
            let _ = pair;
            combined = Some(match combined {
                None => one,
                Some(previous) => TExpr {
                    ty: Ty::Bool,
                    span,
                    kind: TExprKind::Binary(BinOp::And, Box::new(previous), Box::new(one)),
                },
            });
        }
        let tail = combined.unwrap_or(TExpr { ty: Ty::Bool, span, kind: TExprKind::Bool(true) });
        let block = TBlock { stmts, tail: Some(Box::new(tail)), ty: Ty::Bool, diverges: false };
        let call = TExpr { ty: Ty::Bool, span, kind: TExprKind::Block(block) };
        let kind = match op {
            BinOp::Ne => TExprKind::Binary(
                BinOp::Eq,
                Box::new(call),
                Box::new(TExpr { ty: Ty::Bool, span, kind: TExprKind::Bool(false) }),
            ),
            _ => call.kind,
        };
        Some(Ok((Ty::Bool, kind)))
    }

    /// One element of a tuple comparison, read from the two places' `at`-th field.
    fn element_eq(
        &mut self,
        member: Ty,
        left: TPlace,
        right: TPlace,
        at: u32,
        span: Span,
    ) -> Result<TExpr, ()> {
        let field = |place: &TPlace| TPlace {
            local: place.local,
            projections: [place.projections.clone(), vec![TProjection::Field(at)]].concat(),
        };
        let (left, right) = (field(&left), field(&right));
        let seen = self.representative(member);
        match seen {
            // A nested tuple compares the same way, through the two fields.
            Ty::Tuple(_) => match self.tuple_comparison(
                BinOp::Eq,
                ComparisonOperand::Place(left, seen),
                ComparisonOperand::Place(right, seen),
                span,
            ) {
                Some(Ok((_, kind))) => Ok(TExpr { ty: Ty::Bool, span, kind }),
                Some(Err(())) => Err(()),
                None => unreachable!("a tuple on both sides answers above"),
            },
            // A scalar, a `char` and a `bool` are an instruction's comparison.
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char => Ok(TExpr {
                ty: Ty::Bool,
                span,
                kind: TExprKind::Binary(
                    BinOp::Eq,
                    Box::new(TExpr { ty: seen, span, kind: TExprKind::Read { place: left } }),
                    Box::new(TExpr { ty: seen, span, kind: TExprKind::Read { place: right } }),
                ),
            }),
            // Everything else — a `&str`, a struct, an enum — is its own
            // `PartialEq`, which the ordinary comparison path answers by borrowing
            // the two fields as places.
            other => match self.comparison_call(
                BinOp::Eq,
                ComparisonOperand::Place(left, other),
                ComparisonOperand::Place(right, other),
                span,
            ) {
                Some(Ok((_, kind))) => Ok(TExpr { ty: Ty::Bool, span, kind }),
                Some(Err(())) => Err(()),
                None => {
                    // An element with no equality this build lowers — a slice, a
                    // `String` — is named rather than compared by its address.
                    refusal(
                        self.diags,
                        span,
                        &format!("an equality comparison between two `{}`s", self.shown(other)),
                    );
                    Err(())
                }
            },
        }
    }

    /// One comparison operand as a place: a place stays as it is, and a value is
    /// read once into a slot of its own, which is the statement list the caller is
    /// building.
    fn materialise_operand(
        &mut self,
        operand: ComparisonOperand,
        ty: Ty,
        span: Span,
        stmts: &mut Vec<TStmt>,
    ) -> TPlace {
        match operand {
            ComparisonOperand::Place(place, _) => place,
            ComparisonOperand::Value(value, _) => {
                self.locals.push(LocalDecl {
                    name: "<operand>".to_owned(),
                    ty,
                    mutable: false,
                    param: false,
                    span,
                    scope: *self.scopes.last().unwrap_or(&0),
                    moved: false,
                    init: true,
                    assigned: true,
                    untyped: false,
                });
                let local = (self.locals.len() - 1) as LocalId;
                stmts.push(TStmt::Let { local, init: Some(value) });
                TPlace { local, projections: Vec::new() }
            }
        }
    }

    fn check_binary(
        &mut self,
        op: BinOp,
        left: &ExprTree,
        right: &ExprTree,
        span: Span,
        expected: Option<Ty>,
    ) -> Result<(Ty, TExprKind), ()> {
        // A comparison of two places of one type this crate declares is that
        // type's own `PartialEq`/`PartialOrd` impl, and a `&str` place compares
        // byte for byte. It is decided on the places themselves — borrowing them
        // rather than reading them — so a comparison does not move what it looks
        // at, which is what rustc's `==` does with two structs.
        if op.is_comparison() {
            if let Some(made) = self.place_comparison(op, left, right, span) {
                return made;
            }
        }
        // A comparison reads what it looks at: an operand checked as a value for
        // the shapes below is put back the way it was, so comparing two structs
        // does not move either of them.
        let saved_moves = op.is_comparison().then(|| self.move_flags());
        // An arithmetic result is its operands' type, so the position's
        // expectation names the left operand's literals: `(1 << EXP) / 100 + 1`
        // under a `u32` annotation is `u32` all the way down, where the shift's
        // own fallback would otherwise settle the `1` at `i32`. A comparison's
        // expectation is a `bool` and names neither side.
        let hint = match expected.map(|ty| self.representative(ty)) {
            Some(ty) if ty.is_numeric() && !op.is_comparison() => Some(ty),
            _ => None,
        };
        let left = self.check_expr(left, hint)?;
        let left_ty = self.representative(left.ty);
        // An `Option` on the left names the right-hand side's payload: `next() !=
        // Some("rustc 1")` has nothing else to take the `Some`'s type from.
        let right = match left_ty {
            Ty::Option { .. } => self.check_expr(right, Some(left_ty))?,
            // A settled integer on the left names what the right one is: `n < 1 <<
            // 83` on a `u128` is a `u128` shift, and the literal on either side
            // takes the other's width rather than the fallback. A shift's count is
            // the exception — it is any integer type — so it is left to itself.
            Ty::Int(_) if !matches!(op, BinOp::Shl | BinOp::Shr) => self.check_expr(right, Some(left_ty))?,
            _ => self.check_expr(right, None)?,
        };
        let right_ty = self.representative(right.ty);
        // A comparison of two values of one type this crate declares is that
        // type's own `PartialEq`/`PartialOrd` impl — the one a `#[derive]` wrote or
        // a program did — and a `&str` compares byte for byte. Both are decided
        // before the numeric operators, which own everything below.
        // A comparison of two values that are not places — two variant
        // constructors, two call results — takes the same impl, each side in a
        // temporary of its own. A place on either side was answered above, where
        // borrowing it did not read it; here the operand was read as a value, so
        // the *place* it read is put back. What the operand's own subexpressions
        // moved stands: `x == wrap(t)` still moves `t`, exactly as rustc's does.
        // An `==` on two tuples is their elements' equality, and it is decided
        // here because a tuple has no impl to look up. Each side is read once —
        // the block this returns binds them — so a call on either side runs once.
        if op.is_comparison() && (matches!(left_ty, Ty::Tuple(_)) || matches!(right_ty, Ty::Tuple(_))) {
            if let Some(made) = self.tuple_comparison(
                op,
                ComparisonOperand::Value(left.clone(), left_ty),
                ComparisonOperand::Value(right.clone(), right_ty),
                span,
            ) {
                return made;
            }
        }
        // Two pointers compare by address: each side is read as a `usize`
        // (`ptrtoint` at the backend), which is the comparison rustc makes
        // for `==` on raw pointers and references alike.
        if matches!(op, BinOp::Eq | BinOp::Ne) {
            let pointerish = |ty: Ty| matches!(ty, Ty::RawPtr { .. } | Ty::Ptr(_) | Ty::PrimRef { .. } | Ty::RefTo { .. });
            if pointerish(left_ty) && pointerish(right_ty) {
                let as_usize = |value: TExpr| TExpr {
                    ty: Ty::Int(IntTy::Usize),
                    span: value.span,
                    kind: TExprKind::Cast { value: Box::new(value), to: Ty::Int(IntTy::Usize) },
                };
                return Ok((
                    Ty::Bool,
                    TExprKind::Binary(op, Box::new(as_usize(left)), Box::new(as_usize(right))),
                ));
            }
        }
        if op.is_comparison() && self.comparable_by_impl(left_ty, right_ty) {
            self.restore_read_operands([&left, &right], saved_moves.as_deref());
            return self
                .comparison_call(op, ComparisonOperand::Value(left, left_ty), ComparisonOperand::Value(right, right_ty), span)
                .expect("a comparable pair");
        }
        // `String + &str`: rustc's `Add<&str> for String`, which takes the left
        // side by value and grows its buffer. It is not the numeric operator, so it
        // is read before the two sides are unified.
        // A comparison involving a `String` is rustc's `PartialEq<str>`, which this
        // build has no impl for: refused by name, because `E0277` would tell the
        // reader rustc refuses a program it compiles.
        // `a == b` with an `OsString`, an `OsStr`, a `Path` or a `PathBuf` on either
        // side: rustc compares through `PartialEq` impls this build does not
        // declare (`impl PartialEq<&str> for OsString` and the rest), and the answer
        // is the two texts compared byte for byte. `rustc_bootstrap == "1"` in a
        // build script is this comparison.
        if op.is_comparison() && (self.is_text_ty(left_ty) || self.is_text_ty(right_ty)) {
            self.restore_read_operands([&left, &right], saved_moves.as_deref());
            let shown_left = self.shown(left_ty);
            match (self.text_view(span, left), self.text_view(span, right)) {
                (Some(left), Some(right)) => return Ok((Ty::Bool, TExprKind::Binary(op, Box::new(left), Box::new(right)))),
                _ => {
                    refusal(
                        self.diags,
                        span,
                        &format!(
                            "a comparison between `{}` and `{}` (one of them is not text)",
                            shown_left,
                            self.shown(right_ty)
                        ),
                    );
                    return Err(());
                }
            }
        }
        if op.is_comparison() && (left_ty == Ty::String || right_ty == Ty::String) {
            refusal(
                self.diags,
                span,
                &format!(
                    "a comparison between `{}` and `{}` (this build has no `PartialEq` for `String`)",
                    self.shown(left_ty),
                    self.shown(right_ty)
                ),
            );
            return Err(());
        }
        if op == BinOp::Add && left_ty == Ty::String {
            if right_ty != Ty::Str {
                self.diags.error(
                    Code::TYPE_MISMATCH,
                    span,
                    format!("mismatched types: expected `&str`, found `{}`", self.shown(right_ty)),
                );
                return Err(());
            }
            return Ok((Ty::String, TExprKind::StringAdd { value: Box::new(left), bytes: Box::new(right) }));
        }
        // The operator decides what the two sides must agree on. An open literal
        // variable takes the other side's type, which is how `let x: i64 = 1; x + 1`
        // types without an annotation on the literal.
        let unified = match (op, left_ty, right_ty) {
            // A shift's count is any integer type, so the two sides need not agree:
            // `x << 3u32` on a `u8` is ordinary Rust. An open literal on either
            // side settles on the fallback, because codegen needs a width.
            (BinOp::Shl | BinOp::Shr, _, _) => {
                if !left_ty.is_integral() || !right_ty.is_integral() {
                    self.diags.error(
                        Code::BAD_OPERATOR_OPERAND,
                        span,
                        format!(
                            "no implementation for `{} {} {}`",
                            self.shown(left_ty),
                            op.symbol(),
                            self.shown(right_ty)
                        ),
                    );
                    return Err(());
                }
                // An open literal on the left settles on what the position asks
                // for — `n < 1 << 83` on a `u128` shifts a `u128` — and on the
                // fallback only when nothing asked.
                let fallback = match expected.map(|ty| self.representative(ty)) {
                    Some(Ty::Int(int)) => Ty::Int(int),
                    _ => Ty::Int(IntTy::I32),
                };
                let settled = match left_ty {
                    Ty::IntVar(_) => {
                        self.unify(left.ty, fallback);
                        fallback
                    }
                    other => other,
                };
                if matches!(right_ty, Ty::IntVar(_)) {
                    self.unify(right.ty, fallback);
                }
                settled
            }
            (BinOp::And | BinOp::Or, Ty::Bool, Ty::Bool) => Ty::Bool,
            // rustc implements the three bit operators for `bool` as well.
            (BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor, Ty::Bool, Ty::Bool) => Ty::Bool,
            (BinOp::And | BinOp::Or, Ty::Bool, _) | (BinOp::And | BinOp::Or, _, _) => {
                // rustc types both sides of `&&`/`||` as `bool`, and a non-bool
                // operand is E0308, not an operator that does not apply.
                let offender = match left_ty {
                    Ty::Bool => right_ty,
                    other => other,
                };
                let message = format!(
                    "mismatched types: expected `bool`, found `{}`",
                    self.shown(offender)
                );
                self.diags.error(Code::TYPE_MISMATCH, span, message);
                return Err(());
            }
            // Two `Option`s of the same payload type compare by tag and then by
            // payload: rustc's `PartialEq` for `Option<T>` derives exactly that,
            // and the corpus pins it against rustc's own answer.
            (BinOp::Eq | BinOp::Ne, Ty::Option { elem }, Ty::Option { elem: other })
                if elem == other && comparable_elem(elem) =>
            {
                Ty::Option { elem }
            }
            _ => match self.unify(left.ty, right.ty) {
                // `bool` is `PartialOrd` and `PartialEq`, so `true < false` and
                // `a == b` on two bools are legal.
                Some(ty) if ty.is_numeric() || (op.is_comparison() && ty == Ty::Bool) => ty,
                // A `char` has an order and an equality and no arithmetic.
                Some(Ty::Char) if op.is_comparison() => Ty::Char,
                // The two sides agree on a type the operator has no meaning for
                // (`true + 1`): rustc's E0369 for arithmetic, E0277 for a
                // comparison.
                Some(ty) => {
                    let message = match op.is_arithmetic() {
                        true => self.arithmetic_message(op, left.ty, right.ty),
                        false => format!(
                            "binary operation `{}` cannot be applied to type `{}`",
                            op.symbol(),
                            self.shown(ty)
                        ),
                    };
                    let code = match op.is_arithmetic() {
                        true => Code::ARITHMETIC_ON_TYPE,
                        false => Code::BAD_OPERATOR_OPERAND,
                    };
                    self.diags.error(code, span, message);
                    return Err(());
                }
                // The two sides do not agree on one type, and rustc's code says
                // which side failed: an operator with no meaning for the left
                // operand is E0369, for the right operand E0277, and two concrete
                // numeric types that do not agree are E0308 against the second.
                None => {
                    // A comparison of two types that do not agree is rustc's
                    // E0277, worded `can't compare `i32` with `f64``.
                    if !op.is_arithmetic() {
                        let message = format!(
                            "can't compare `{}` with `{}`",
                            self.shown(left_ty),
                            self.shown(right_ty)
                        );
                        self.diags.error(Code::BAD_OPERATOR_OPERAND, span, message);
                        return Err(());
                    }
                    // Arithmetic names which side failed: the left operand's
                    // trait is E0369, the right operand's E0277, an unsized
                    // operand beside a concrete numeric type is E0277 (rustc
                    // reports the trait, not a mismatch), and two concrete
                    // numeric types that do not agree are E0308 against the
                    // second operand.
                    let numeric = |ty: Ty| ty.is_numeric() || matches!(ty, Ty::IntVar(_) | Ty::FloatVar(_));
                    let unsized_number = |ty: Ty| matches!(ty, Ty::IntVar(_) | Ty::FloatVar(_));
                    let both_concrete = !unsized_number(left_ty) && !unsized_number(right_ty);
                    if !numeric(left_ty) || !numeric(right_ty) || !both_concrete {
                        let message = self.arithmetic_message(op, left.ty, right.ty);
                        let code = match (numeric(left_ty), numeric(right_ty)) {
                            (false, _) => Code::ARITHMETIC_ON_TYPE,
                            _ => Code::BAD_OPERATOR_OPERAND,
                        };
                        self.diags.error(code, span, message);
                        return Err(());
                    }
                    let message = format!(
                        "mismatched types: expected `{}`, found `{}`",
                        self.shown(right_ty),
                        self.shown(left_ty)
                    );
                    self.diags.error(Code::TYPE_MISMATCH, span, message);
                    return Err(());
                }            },
        };
        let ty = match op.is_comparison() || matches!(op, BinOp::And | BinOp::Or) {
            true => Ty::Bool,
            false => unified,
        };
        // An `Option` comparison is not one instruction: two tags and, when both
        // are set, two payloads. It is its own shape for that reason, the way `?`
        // and a `for` loop are.
        if matches!(op, BinOp::Eq | BinOp::Ne) && matches!(left_ty, Ty::Option { .. }) {
            let negated = op == BinOp::Ne;
            return Ok((ty, TExprKind::OptionEq { left: Box::new(left), right: Box::new(right), negated }));
        }
        Ok((ty, TExprKind::Binary(op, Box::new(left), Box::new(right))))
    }

    /// What a struct literal's path names: the struct, or the enum and the variant
    /// its last segment names. A path may start anywhere — `P`, `shapes::P`,
    /// `crate::shapes::P`, `shapes::E::V` — so the whole path is read as a type
    /// first and, failing that, its last segment as a variant of the type before.
    fn struct_lit_target(&mut self, path: &[String], span: Span) -> Result<(DefId, u32), ()> {
        if let Some(def) = self.try_type_path(path, span) {
            return match self.res.adt(def).map(|adt| adt.kind) {
                Some(AdtKind::Struct) => Ok((def, 0)),
                Some(AdtKind::Enum) => {
                    let name = self.res.adt_name(def).unwrap_or("this enum").to_owned();
                    self.diags.error(
                        Code::NO_FIELD,
                        span,
                        format!("expected struct, variant or union type, found enum `{name}`"),
                    );
                    Err(())
                }
                None => Err(()),
            };
        }
        // A name two globs disagree about is rustc's E0659, whatever the literal
        // would have been.
        if path.len() == 1 && self.ambiguous_name(&path[0], Namespace::Type, span) {
            return Err(());
        }
        // A variant a glob brought into scope: `use a::E::*;` makes `V { … }` a
        // literal of the enum's struct variant.
        if path.len() == 1 {
            if let Some((def, variant)) = self.glob_variant_of(&path[0]) {
                return Ok((def, variant));
            }
        }
        // `Self { … }` is a literal of the type the block is implementing for.
        if path.len() == 1 && path[0] == "Self" {
            let Some((def, _inst)) = self.self_ty.and_then(|ty| self.decompose(ty)) else {
                self.diags.error(
                    Code::SELF_OUTSIDE_IMPL,
                    span,
                    "can't use `Self` outside of an impl or trait",
                );
                return Err(());
            };
            return Ok((def, 0));
        }
        if let Some((name, qualifier)) = path.split_last() {
            if let Some(def) = self.try_type_path(qualifier, span) {
                match self.variant_of(def, name) {
                    Some(variant) => return Ok((def, variant)),
                    None => {
                        self.diags.error(
                            Code::NO_METHOD,
                            span,
                            format!("cannot find variant `{name}` in {}", self.res.type_kind_name(Ty::Adt(def))),
                        );
                        return Err(());
                    }
                }
            }
        }
        // The path may name something that is not a type at all — a module or a
        // function — and rustc says which (`E0574`) rather than "cannot find".
        let written = path.join("::");
        if let Some(kind) = self.res.non_struct_kind(self.store, self.module, path) {
            self.diags.error(
                Code::STRUCT_LIT_NOT_STRUCT,
                span,
                format!("expected struct, variant or union type, found {kind} `{written}`"),
            );
            return Err(());
        }
        // Neither reading landed: the path names no type at all, which is rustc's
        // "cannot find struct, variant or union type" — the code a struct literal
        // path gets where the same path in expression position gets E0425 and a
        // type position gets E0425 or E0433.
        let name = path.last().cloned().unwrap_or_default();
        if path.len() == 1 {
            self.diags.error(
                Code::STRUCT_NOT_FOUND,
                span,
                format!("cannot find struct, variant or union type `{name}` in this scope"),
            );
            return Err(());
        }
        let qualifier = &path[..path.len() - 1];
        match self.res.item_path(self.store, self.module, path, false, Namespace::Type, span) {
            Err(error) if error.code != Code::TYPE_NOT_FOUND => self.diags.error(error.code, span, error.message),
            _ => match self.res.module_path(self.store, self.module, qualifier, false, span) {
                Ok(module) => {
                    let at = self.res.module_name(module);
                    let where_ = if at == "the crate root" { at } else { format!("module `{at}`") };
                    self.diags.error(
                        Code::STRUCT_NOT_FOUND,
                        span,
                        format!("cannot find struct, variant or union type `{name}` in {where_}"),
                    );
                }
                Err(error) => self.diags.error(error.code, span, error.message),
            },
        }
        Err(())
    }

    /// One call, as written: a bare name (`f(…)`, `Point(…)`) or a qualified one
    /// (`Point::new(…)`, `Shape::Circle(…)`).
    fn check_call(
        &mut self,
        callee: &[String],
        callee_span: Span,
        type_args: &[TySrc],
        args: &[ExprTree],
        hint: Option<Ty>,
        span: Span,
    ) -> Result<TExpr, ()> {
        // A turbofish names the instantiation of a function item, which is the
        // one shape this build checks it against. A constructor, an associated
        // function and a call through a value have their own instantiation rules,
        // so a written one there is refused by name rather than handed over and
        // ignored.
        let type_args_ok = |checker: &mut Self, at: Span| -> bool {
            if type_args.is_empty() {
                return true;
            }
            let written = type_args.iter().map(TySrc::describe).collect::<Vec<_>>().join(", ");
            checker.diags.error(
                Code::UNSUPPORTED,
                at,
                format!(
                    "`{}` is called with explicit type arguments ({written}), and this build settles type arguments only for a function item",
                    callee.join("::")
                ),
            );
            false
        };
        // A name bound to a value is called through that value: a closure, a
        // function pointer, or a function item held in a local. A name bound to no
        // local is resolved as an item path below, which is what keeps `f(…)` for a
        // function of this crate a direct call.
        if let [name] = callee {
            if self.lookup_local(name).is_some() || self.captured_name(name) {
                let callee_expr = ExprTree {
                    span: callee_span,
                    kind: ExprKind::Path(Box::new(PathExpr { segments: callee.to_vec(), span: callee_span })),
                };
                // The callee is checked here rather than through `check_expr`, so a
                // local that is both a value and a type name still calls its value.
                if !type_args_ok(self, callee_span) {
                    return Err(());
                }
                return self.check_value_call(&callee_expr, args, span);
            }
        }
        if callee.len() > 1 {
            let Some((item, qualifier)) = callee.split_last() else { unreachable!("a path has a segment") };
            // `core::ptr::write(dest, value)` / `ptr::write`: the prelude's
            // `ptr` module declares no `write` (a `*mut T` over a type
            // parameter is a shape no signature there can spell), so the
            // spelling is read here as the store `*dest = value` is — the
            // shape ryu's `mul_shift_all_64` writes both bounds through.
            // `ptr::read` is the same read `*src` is.
            if item == "write" && args.len() == 2 && (qualifier.iter().map(String::as_str).collect::<Vec<_>>() == ["ptr"] || qualifier.iter().map(String::as_str).collect::<Vec<_>>() == ["core", "ptr"] || qualifier.iter().map(String::as_str).collect::<Vec<_>>() == ["std", "ptr"]) {
                if !type_args_ok(self, callee_span) {
                    return Err(());
                }
                self.require_unsafe(span, "a call to `ptr::write`")?;
                let ptr = self.check_expr(&args[0], None)?;
                let (elem_ty, mutable) = match self.representative(ptr.ty) {
                    Ty::RawPtr { elem, mutable } => (elem.ty(), mutable),
                    other => {
                        self.diags.error(
                            Code::TYPE_MISMATCH,
                            span,
                            format!("mismatched types: expected a raw pointer, found `{}`", self.shown(other)),
                        );
                        return Err(());
                    }
                };
                if !mutable {
                    self.diags.error(
                        Code::BORROW_AS_MUTABLE,
                        span,
                        "cannot assign through a shared reference or a `*const` pointer".to_owned(),
                    );
                    return Err(());
                }
                let value = self.check_expr(&args[1], Some(elem_ty))?;
                let value = self.coerce(span, elem_ty, value)?;
                return Ok(TExpr { ty: Ty::Unit, span, kind: TExprKind::DerefAssign { ptr: Box::new(ptr), value: Box::new(value) } });
            }
            if item == "read" && args.len() == 1 && (qualifier.iter().map(String::as_str).collect::<Vec<_>>() == ["ptr"] || qualifier.iter().map(String::as_str).collect::<Vec<_>>() == ["core", "ptr"] || qualifier.iter().map(String::as_str).collect::<Vec<_>>() == ["std", "ptr"]) {
                if !type_args_ok(self, callee_span) {
                    return Err(());
                }
                self.require_unsafe(span, "a call to `ptr::read`")?;
                let ptr = self.check_expr(&args[0], None)?;
                let elem_ty = match self.representative(ptr.ty) {
                    Ty::RawPtr { elem, .. } => elem.ty(),
                    other => {
                        self.diags.error(
                            Code::TYPE_MISMATCH,
                            span,
                            format!("mismatched types: expected a raw pointer, found `{}`", self.shown(other)),
                        );
                        return Err(());
                    }
                };
                return Ok(TExpr { ty: elem_ty, span, kind: TExprKind::Deref(Box::new(ptr)) });
            }
            if matches!(item.as_str(), "copy_nonoverlapping" | "copy") && args.len() == 3 && (qualifier.iter().map(String::as_str).collect::<Vec<_>>() == ["ptr"] || qualifier.iter().map(String::as_str).collect::<Vec<_>>() == ["core", "ptr"] || qualifier.iter().map(String::as_str).collect::<Vec<_>>() == ["std", "ptr"]) {
                if !type_args_ok(self, callee_span) {
                    return Err(());
                }
                let overlapping = item == "copy";
                self.require_unsafe(span, if overlapping { "a call to `ptr::copy`" } else { "a call to `ptr::copy_nonoverlapping`" })?;
                let src = self.check_expr(&args[0], None)?;
                let dst = self.check_expr(&args[1], None)?;
                let count = self.check_expr(&args[2], Some(Ty::Int(IntTy::Usize)))?;
                let count = self.coerce(span, Ty::Int(IntTy::Usize), count)?;
                let elem_of = |ty: Ty| match self.representative(ty) {
                    Ty::RawPtr { elem, .. } => Some(elem),
                    _ => None,
                };
                let (Some(src_elem), Some(dst_elem)) = (elem_of(src.ty), elem_of(dst.ty)) else {
                    self.diags.error(
                        Code::TYPE_MISMATCH,
                        span,
                        "mismatched types: expected raw pointers".to_owned(),
                    );
                    return Err(());
                };
                if src_elem != dst_elem {
                    self.diags.error(
                        Code::TYPE_MISMATCH,
                        span,
                        format!(
                            "mismatched types: expected `*mut {}`, found `*const {}`",
                            dst_elem.ty().name(),
                            src_elem.ty().name()
                        ),
                    );
                    return Err(());
                }
                return Ok(TExpr {
                    ty: Ty::Unit,
                    span,
                    kind: TExprKind::PtrCopy { src: Box::new(src), dst: Box::new(dst), count: Box::new(count), overlapping },
                });
            }
            // `Shape::Circle(…)` is a constructor and `Point::new(…)` an
            // associated function; both are reached through a type, wherever the
            // type's path starts.
            if qualifier.len() == 1 && qualifier[0] == "Self" {
                let Some(self_ty) = self.self_ty else {
                    self.diags.error(
                        Code::SELF_OUTSIDE_IMPL,
                        callee_span,
                        "can't use `Self` outside of an impl or trait",
                    );
                    return Err(());
                };
                if !type_args_ok(self, callee_span) {
                    return Err(());
                }
                return self.check_assoc_on(self_ty, "Self", item, callee_span, args, hint, span);
            }
            // `T::method(…)` where `T` is a generic parameter: the parameter stands
            // for one concrete type at this instantiation, and the call resolves
            // through it like any other type's.
            if qualifier.len() == 1 {
                // `u8::f(…)`: a primitive's associated function comes from an impl
                // of the trait that declares it, exactly as a declared type's does.
                if let Some(ty) = self.param_ty(&qualifier[0]).or_else(|| primitive_ty(&qualifier[0])) {
                    if !type_args_ok(self, callee_span) {
                        return Err(());
                    }
                    return self.check_assoc_on(ty, &qualifier[0], item, callee_span, args, hint, span);
                }
            }
            if let Some(def) = self.try_type_path(qualifier, callee_span) {
                if let Some(variant) = self.variant_of(def, item) {
                    if !type_args_ok(self, callee_span) {
                        return Err(());
                    }
                    return self.check_variant_ctor(def, Vec::new(), variant, args, hint, span);
                }
                // A list written on the type is the type's own: `MaybeUninit::<u8>::uninit(…)`
                // is `<MaybeUninit<u8>>::uninit`, so the function resolves on that
                // instantiation rather than on the open type.
                let self_ty = match type_args.is_empty() {
                    true => {
                        if !type_args_ok(self, callee_span) {
                            return Err(());
                        }
                        Ty::Adt(def)
                    }
                    false => match self.written_type_args(def, &qualifier.join("::"), type_args, callee_span) {
                        Some(ty) => ty,
                        None => return Err(()),
                    },
                };
                return self.check_assoc_on(self_ty, &qualifier.join("::"), item, callee_span, args, hint, span);
            }
            // Not a qualifier over a type: the whole path may name a tuple struct's
            // constructor (`shapes::Point(…)`) — the same shape as a bare `P(…)`,
            // read through the module path — or a function in another module
            // (`shapes::area(…)`). When none reads, the path error is worth
            // printing.
            if let Some(def) = self.try_type_path(callee, callee_span) {
                match self.res.adt(def).map(|adt| (adt.kind, adt.variants[0].tuple)) {
                    // Only a *tuple* struct is a constructor: a braced struct's
                    // fields are named, so `m::P()` is not its construction — and
                    // where a function of that name exists, the call is that
                    // function's, exactly as the bare spelling does it.
                    Some((AdtKind::Struct, true)) => {
                        if !type_args_ok(self, callee_span) {
                            return Err(());
                        }
                        return self.check_variant_ctor(def, Vec::new(), 0, args, hint, span);
                    }
                    Some((AdtKind::Struct, false)) => {
                        // A value of that path decides: a function of the same name
                        // is the call (fall through to the path lookup below), the
                        // unit struct's own value is rustc's E0618, and no value at
                        // all is E0423.
                        let value =
                            self.res.item_path(self.store, self.module, callee, false, Namespace::Value, callee_span).ok();
                        match value {
                            Some(value) if self.res.sig(value).is_some() => {}
                            Some(_) => {
                                self.diags.error(
                                    Code::NOT_CALLABLE,
                                    callee_span,
                                    format!("expected function, found `{}`", callee.join("::")),
                                );
                                return Err(());
                            }
                            None => {
                                self.diags.error(
                                    Code::NOT_A_FUNCTION,
                                    callee_span,
                                    format!("expected function, found `{}`", callee.join("::")),
                                );
                                return Err(());
                            }
                        }
                    }
                    Some((AdtKind::Enum, _)) => {
                        self.diags.error(
                            Code::EXPECTED_VALUE_FOUND_ENUM,
                            callee_span,
                            format!("expected value, found enum `{}`", callee.join("::")),
                        );
                        return Err(());
                    }
                    None => {}
                }
            }
            if let Some(def) = self.try_value_path(callee, callee_span) {
                let Some(sig) = self.res.sig(def).cloned() else {
                    refusal(self.diags, callee_span, &format!("calling `{}`, which is not a function", callee.join("::")));
                    return Err(());
                };
                if let Some(rw) = self.check_iter_once(def, args, span)? {
                    return Ok(rw);
                }
                self.require_unsafe_callee(def, span)?;
                let (shape, checked, inst) = self.bind_generics(&sig, def, type_args, args, span)?;
                return Ok(TExpr { ty: shape.ret, span, kind: TExprKind::Call { callee: def, inst, args: checked } });
            }
            // A path that names a private type is that type's privacy error, not
            // "cannot find value": rustc reports the constructor of a private tuple
            // struct under E0603.
            if let Err(error) = self.res.item_path(self.store, self.module, callee, false, Namespace::Type, callee_span) {
                if error.code == Code::PRIVATE_ITEM {
                    self.diags.error(error.code, callee_span, error.message);
                    return Err(());
                }
            }
            if let Err(error) = self.res.item_path(self.store, self.module, callee, false, Namespace::Value, callee_span) {
                self.diags.error(error.code, callee_span, error.message);
            }
            return Err(());
        }
        let callee = callee.first().map(String::as_str).unwrap_or_default();
        // A binding shadows an item of the same name, so `let big = 42; big()` is
        // a call of an `i32`: rustc's E0618. Resolving the item anyway called the
        // function the binding hides.
        if let Some(local) = self.lookup_local(callee) {
            let ty = self.representative(self.locals[local as usize].ty);
            self.diags.error(
                Code::NOT_CALLABLE,
                callee_span,
                format!("expected function, found `{}`", self.shown(ty)),
            );
            return Err(());
        }
        // A name two globs disagree about is rustc's E0659, before anything is
        // said about what kind of thing it was.
        if self.ambiguous_name(callee, Namespace::Value, callee_span) {
            return Err(());
        }
        // A tuple variant a glob brought into scope is a constructor like any
        // other: `use a::E::*;` then `V(1)`.
        if let Some((def, variant)) = self.glob_variant_of(callee) {
            if !type_args_ok(self, callee_span) {
                return Err(());
            }
            return self.check_variant_ctor(def, Vec::new(), variant, args, hint, span);
        }
        // A tuple `struct`'s constructor is named like a function and is not one:
        // its fields are their own types, checked positionally.
        if let Some(def) = self.lookup_type(callee) {
            let Some(adt) = self.res.adt(def) else {
                refusal(self.diags, callee_span, &format!("calling `{callee}`"));
                return Err(());
            };
            // A tuple struct written with parentheses is a constructor even with
            // no fields (`struct P(); P()`), while `struct P;` is a value that
            // cannot be called.
            if adt.kind == AdtKind::Struct && adt.variants[0].tuple {
                if !type_args_ok(self, callee_span) {
                    return Err(());
                }
                return self.check_variant_ctor(def, Vec::new(), 0, args, hint, span);
            }
            // A braced struct or an enum is not a constructor, so `x()` may still be
            // a call of a function of that name — a type and a function may share
            // one — and only when there is none is it rustc's E0618.
            match self.lookup_value(callee) {
                // A function of that name: the call is its call.
                Some(value) if self.res.sig(value).is_some() => {}
                // A value of that name that is not a function — a unit struct's own
                // value binding is one — is rustc's E0618.
                Some(_) => {
                    self.diags.error(
                        Code::NOT_CALLABLE,
                        callee_span,
                        format!("expected function, found `{callee}`"),
                    );
                    return Err(());
                }
                None => {
                    self.diags.error(
                        Code::NOT_A_FUNCTION,
                        callee_span,
                        format!("expected function, found `{callee}`"),
                    );
                    return Err(());
                }
            }
        }
        let Some(def) = self.lookup_value(callee) else {
            // A module of that name is not a function either, and rustc says which
            // it found: `expected function, found module `b``.
            let segments = vec![callee.to_owned()];
            if self.res.module_path(self.store, self.module, &segments, false, callee_span).is_ok() {
                self.diags.error(
                    Code::NOT_A_FUNCTION,
                    callee_span,
                    format!("expected function, found module `{callee}`"),
                );
                return Err(());
            }
            if !self.ambiguous_name(callee, Namespace::Value, callee_span) {
                self.diags.error(Code::NAME_NOT_FOUND, callee_span, format!("cannot find function `{callee}` in this scope"));
            }
            return Err(());
        };
        if let Some(rw) = self.check_iter_once(def, args, span)? {
            return Ok(rw);
        }
        let Some(sig) = self.sig_of(def) else {
            refusal(self.diags, callee_span, &format!("calling `{callee}`, which is not a function"));
            return Err(());
        };
        let (sig, checked, inst) = self.bind_generics(&sig, def, type_args, args, span)?;
        // `where F: Feed<Item = i64>` asks what the argument's associated type is.
        // The argument's own type is settled here even when the instantiation's
        // parameter is not yet, so the binding is judged against what the call
        // actually passes.
        let params = self.res.params(def).to_vec();
        let mut broken_assoc = None;
        for (param, checked_arg) in params.iter().zip(checked.iter()) {
            if param.assoc.is_empty() {
                continue;
            }
            let arg_ty = self.settled(checked_arg.ty);
            if let Some(found) = self.res.broken_assoc_bounds(self.store, std::slice::from_ref(param), &[arg_ty]).into_iter().next() {
                broken_assoc = Some(found);
                break;
            }
        }
        if let Some((arg, trait_def, name, want, found)) = broken_assoc {
            let trait_name = self.res.trait_name(self.store, trait_def);
            let arg_name = self.shown(arg);
            let want_name = self.res.ty_name(want);
            let message = match found {
                Some(found) => {
                    let found_name = self.res.ty_name(found);
                    format!("the trait bound `{arg_name}: {trait_name}` is not satisfied: the associated type `{name}` is `{found_name}`, not `{want_name}`")
                }
                None => format!("the trait bound `{arg_name}: {trait_name}` is not satisfied: nothing here binds the associated type `{name}`, and the bound asks for `{want_name}`"),
            };
            self.res.reported_assoc = Some((arg, trait_def, name));
            self.diags.error(Code::ASSOC_TYPE_MISMATCH, span, message);
            return Err(());
        }
        Ok(TExpr { ty: sig.ret, span, kind: TExprKind::Call { callee: def, inst, args: checked } })
    }

    /// `iter::once(value)`: a one-item vector, which is this build's model of
    /// rustc's iterator over one item. The prelude's declaration is a stub, because
    /// a body generic in `T` cannot hold a `Vec<T>` here — so the call is rewritten
    /// into the vector it builds, whichever spelling resolved to it.
    fn check_iter_once(&mut self, def: DefId, args: &[ExprTree], span: Span) -> Result<Option<TExpr>, ()> {
        if self.store.prelude.map(|p| p.iter_once) != Some(def) {
            return Ok(None);
        }
        if args.len() != 1 {
            self.diags.error(
                Code::WRONG_ARG_COUNT,
                span,
                format!("this function takes 1 argument but {} were supplied", args.len()),
            );
            return Err(());
        }
        let value = self.check_expr(&args[0], None)?;
        // A vector of an element that only integer or float fallback would settle is
        // a type this backend cannot lay out, and the failure would name the backend
        // rather than the program. rustc accepts `iter::once(7)` and settles the
        // element at `i32`; a build script's elements are prose (`OsString`, `&str`),
        // so the fallback-only shape is refused by name with the spelling that works
        // rather than left to codegen.
        if matches!(self.representative(value.ty), Ty::IntVar(_) | Ty::FloatVar(_)) {
            refusal(
                self.diags,
                span,
                "an `iter::once` whose element type is only settled by fallback (write the type: `iter::once(7i32)`)",
            );
            return Err(());
        }
        let Some(elem) = ElemTy::of(self.representative(value.ty)) else {
            refusal(self.diags, span, &format!("`iter::once` of a `{}`", self.shown(value.ty)));
            return Err(());
        };
        Ok(Some(TExpr { ty: Ty::Vec { elem }, span, kind: TExprKind::VecOnce { value: Box::new(value) } }))
    }

    /// Check a call's arguments and settle its generic arguments: one open generic
    /// per parameter, substituted into the signature the arguments are checked
    /// against, so `fn twice<T>(x: T) -> T` unifies T with the argument's type — and
    /// with the type the caller's expectation asks of the result.
    /// A call's generic arguments, settled, and the rule a settled one has to
    /// keep. The two are one function so no call site can instantiate an
    /// intrinsic without judging it.
    fn bind_generics(
        &mut self,
        sig: &FnSig,
        def: DefId,
        written: &[TySrc],
        args: &[ExprTree],
        span: Span,
    ) -> Result<(FnSig, Vec<TExpr>, Vec<Ty>), ()> {
        let settled = self.bind_generics_inner(sig, def, written, args, span)?;
        // A `where I: IntoIterator<Item = Comparator>` on the callee asks what the
        // instantiation's associated type is, and the call is where that is settled:
        // an argument that is still a variable here is the type it stands for.
        let settled_inst: Vec<Ty> = settled.2.iter().map(|ty| self.settled(*ty)).collect();
        if !self.report_assoc_bounds(def, &settled_inst, span) {
            return Err(());
        }
        if !self.judge_intrinsic_call(def, &settled.0, span) {
            return Err(());
        }
        Ok(settled)
    }

    /// Whether a call is one of the constructors this build reads itself rather
    /// than resolving to an item: `Some`, `Ok`/`Err`, `String::new`/`from`, and a
    /// `Vec`, `HashMap` or `Box` constructor. Each is shadowed by a crate's own
    /// declaration of the same name, which is why each test is "no item of that
    /// name exists here".
    fn is_builtin_ctor(&mut self, callee: &[String]) -> bool {
        let declared = |checker: &mut Self, name: &str| checker.res.lookup_value(checker.store, checker.module, name).is_some();
        match callee {
            [name] if matches!(name.as_str(), "Some" | "None" | "Ok" | "Err") => {
                let name = name.clone();
                !declared(self, &name)
            }
            [qualifier, item] => match qualifier.as_str() {
                "String" => {
                    let declared_type = self.res.lookup_type(self.store, self.module, "String").is_some();
                    !declared_type && matches!(item.as_str(), "new" | "from")
                }
                "Vec" => matches!(item.as_str(), "new" | "with_capacity"),
                "BTreeMap" => item == "new",
                "Box" => item == "new",
                _ => false,
            },
            _ => false,
        }
    }

    /// The rules an intrinsic's *instantiation* has to keep, which a signature
    /// cannot state here: `core::mem::take` is rustc's
    /// `replace(dest, T::default())`, and this build has no `Default` to call — it
    /// writes zeros. Those are the same value for a number, a `bool`, a `char` and
    /// an array of them, and they are not for a struct or an enum whose own
    /// `Default` is something else, so that is the line the call is accepted on.
    fn judge_intrinsic_call(&mut self, def: DefId, shape: &FnSig, span: Span) -> bool {
        let name = self.store.def_name(def).unwrap_or_default();
        // The prelude's own `take<T>` — the one whose body is the intrinsic — and
        // not a formatter's `take(&mut self)` and not a crate's own `fn take<T>`.
        // The file says which library a def belongs to, the name says which
        // function, and one generic parameter says it is the `mem` one. Judged here
        // rather than at the intrinsic it expands to, because this is the call the
        // program wrote and the span that names it.
        let in_prelude = self.store.defs.get(def as usize).is_some_and(|row| self.prelude.contains(&row.file));
        if name != "take" || !in_prelude || self.res.params(def).len() != 1 {
            return true;
        }
        let Some(first) = shape.params.first().copied() else { return true };
        // A `&mut T` this build spells another way stays open here: the call is
        // then refused (or settled) elsewhere, and `take` has nothing to say.
        let Some(pointee) = self.reference_pointee(first) else { return true };
        if zero_is_default(pointee) {
            return true;
        }
        let shown = self.shown(pointee);
        self.diags.error(
            Code::UNSUPPORTED,
            span,
            format!(
                "`core::mem::take` of `{shown}`: this build fills the destination with zeros rather than calling `T::default()`, and only a number, a `bool`, a `char` and an array of them have zeros for their default — `core::mem::replace` writes the value you choose instead"
            ),
        );
        false
    }

    /// What a reference names, with an open generic argument read through the
    /// variable it was settled on: the pointee a call's instantiation is judged by.
    fn reference_pointee(&self, ty: Ty) -> Option<Ty> {
        match self.representative(ty) {
            Ty::Ref { def, .. } => Some(Ty::Adt(def)),
            Ty::PrimRef { elem, .. } => Some(elem.ty()),
            Ty::AppRef { app, .. } => Some(Ty::App(app)),
            // `&Option<T>`, `&Vec<T>`, `&[T; N]`: the pointee row names a type that
            // is not an `Adt`, and the reference is one word to it.
            Ty::RefTo { pointee, .. } => self.store.pointee_of(pointee).map(|pointee| self.representative(pointee)),
            Ty::GenRef { var, .. } => self
                .generic
                .get(var as usize)
                .and_then(|(bound, _)| *bound)
                .map(|bound| self.representative(bound)),
            _ => None,
        }
    }

    /// The type a pattern matches when its scrutinee is a reference: rustc's
    /// default binding mode reads the reference through, so the patterns see what
    /// it names — a struct, an instantiation, or a container such as `&Option<T>`,
    /// whose pointee row is where the name lives. `None` means the scrutinee is not
    /// a reference and its patterns match it as it is.
    fn pattern_pointee(&self, ty: Ty) -> Option<Ty> {
        match self.representative(ty) {
            Ty::Ref { def, .. } => Some(Ty::Adt(def)),
            Ty::AppRef { app, .. } => Some(Ty::App(app)),
            Ty::RefTo { pointee, .. } => self.store.pointee_of(pointee).map(|pointee| self.representative(pointee)),
            _ => None,
        }
    }

    fn bind_generics_inner(
        &mut self,
        sig: &FnSig,
        def: DefId,
        written: &[TySrc],
        args: &[ExprTree],
        span: Span,
    ) -> Result<(FnSig, Vec<TExpr>, Vec<Ty>), ()> {
        let params = self.res.params(def).to_vec();
        if !written.is_empty() {
            // A turbofish names every parameter itself: rustc's E0107 is the
            // arity, and an instantiation from the source is used as written
            // rather than inferred from the arguments.
            if written.len() != params.len() {
                self.diags.error(
                    Code::GENERIC_ARGS,
                    span,
                    format!(
                        "this function takes {} type argument{} but {} {} supplied",
                        params.len(),
                        if params.len() == 1 { "" } else { "s" },
                        written.len(),
                        if written.len() == 1 { "was" } else { "were" }
                    ),
                );
                return Err(());
            }
            let mut inst = Vec::with_capacity(written.len());
            // Each written argument is read at the slot the template declared
            // for it, so a const argument (`enc::<{ N - 16 }>`) in a const
            // parameter's slot folds to its value rather than being read as a
            // type and refused.
            let owner = self.store.def_name(def).unwrap_or("this function").to_owned();
            for (src, slot) in written.iter().zip(params.iter()) {
                match self.arg_of(src, slot, &owner, span) {
                    Some(ty) => inst.push(ty),
                    None => return Err(()),
                }
            }
            let mut shape = FnSig { params: Vec::with_capacity(sig.params.len()), ret: sig.ret };
            for param in &sig.params {
                shape.params.push(self.res.subst_shape(&mut *self.store, *param, &inst));
            }
            shape.ret = self.res.subst_shape(&mut *self.store, sig.ret, &inst);
            let checked = self.check_args(&shape, args, span, &[])?;
            return Ok((shape, checked, inst));
        }
        if params.is_empty() {
            let checked = self.check_args(sig, args, span, &[])?;
            return Ok((sig.clone(), checked, Vec::new()));
        }
        let inst: Vec<Ty> = params.iter().map(|_| self.fresh_generic(span)).collect();
        let mut shape = FnSig { params: Vec::with_capacity(sig.params.len()), ret: sig.ret };
        for param in &sig.params {
            shape.params.push(self.res.subst_shape(&mut *self.store, *param, &inst));
        }
        shape.ret = self.res.subst_shape(&mut *self.store, sig.ret, &inst);
        // A parameter whose type is a generic argument with a `Fn(..)` bound tells a
        // closure written as the argument what its own signature is: that is where
        // `apply(|x| x * 2, 3)` reads `x`'s type from.
        let mut hints: Vec<Option<FnSig>> = Vec::with_capacity(sig.params.len());
        for param in &sig.params {
            let hint = match self.res.subst_shape(&mut *self.store, *param, &inst) {
                // The generic argument is found by the position it has in `inst`,
                // not by its own index: the open arguments are created in template
                // order, and a closure written earlier in the same body has already
                // taken the lower indices for its own variables.
                Ty::GenVar(g) => inst
                    .iter()
                    .position(|ty| matches!(ty, Ty::GenVar(other) if *other == g))
                    .and_then(|index| params.get(index))
                    .and_then(|param| param.call.as_ref())
                    .map(|bound| FnSig {
                        params: bound.sig.params.iter().map(|ty| self.res.subst_shape(&mut *self.store, *ty, &inst)).collect(),
                        ret: self.res.subst_shape(&mut *self.store, bound.sig.ret, &inst),
                    }),
                _ => None,
            };
            hints.push(hint);
        }
        let checked = self.check_args(&shape, args, span, &hints)?;
        shape.ret = self.projection(shape.ret);
        Ok((shape, checked, inst))
    }

    /// A call's arguments against a signature: arity first (rustc's E0061), then
    /// each argument against its parameter's type.
    fn check_args(
        &mut self,
        sig: &FnSig,
        args: &[ExprTree],
        span: Span,
        hints: &[Option<FnSig>],
    ) -> Result<Vec<TExpr>, ()> {
        if args.len() != sig.params.len() {
            self.diags.error(
                Code::WRONG_ARG_COUNT,
                span,
                format!(
                    "this function takes {} argument{} but {} {} supplied",
                    sig.params.len(),
                    if sig.params.len() == 1 { "" } else { "s" },
                    args.len(),
                    if args.len() == 1 { "was" } else { "were" }
                ),
            );
            return Err(());
        }
        let mut checked = Vec::with_capacity(args.len());
        for (index, (arg, param)) in args.iter().zip(sig.params.iter().copied()).enumerate() {
            // An earlier argument may have settled the parameter an associated type
            // is written over (`&mut T::Buffer`), so the expected type is read again
            // here rather than from the signature the call was built with.
            let param = self.projection(param);
            // A closure written as the argument to a `Fn(..)`-bounded parameter is
            // checked against that bound, which is where its parameter types and
            // its return type come from.
            let saved = self.temp_ref_ok;
            self.temp_ref_ok = true;
            let found = match (&arg.kind, hints.get(index).and_then(|hint| hint.as_ref())) {
                (ExprKind::Closure(payload), Some(hint)) => {
                    let ClosureExpr { params, body, by_move, ret } = &**payload;
                    let closure = self.check_closure(arg.span, params, body, *by_move, ret, Some(hint));
                    match closure {
                        Ok(closure) => {
                            let ty = self.expect(arg.span, closure.ty, Some(param))?;
                            Ok(TExpr { ty, ..closure })
                        }
                        Err(()) => Err(()),
                    }
                }
                _ => self.check_expr(arg, Some(param)),
            };
            self.temp_ref_ok = saved;
            let found = found?;
            let found = self.coerce(span, param, found)?;
            // A `Fn(..)` bound's signature is the expected signature of the value
            // passed to it, so a closure *named* as the argument — `let h = || 7;
            // once(h)` — has its own unified with it here. A closure written in
            // place was checked against the hint already; a name was not, and its
            // return type would otherwise keep the fallback width.
            if let Some(hint) = hints.get(index).and_then(|hint| hint.as_ref()) {
                self.apply_call_hint(found.ty, hint);
            }
            checked.push(found);
        }
        Ok(checked)
    }

    /// A method call on a trait object: `e.description()` where `e: &dyn Error`.
    ///
    /// The method is found by name in the flattened table, which fixes its slot.
    /// Its signature is the trait's own declaration — a `dyn` method cannot name
    /// `Self`, because object safety refused the trait otherwise — so the written
    /// arguments are checked against it directly and nothing is instantiated.
    #[allow(clippy::too_many_arguments)]
    fn check_dyn_call(
        &mut self,
        trait_def: DefId,
        mutable: bool,
        owned: bool,
        receiver: TExpr,
        receiver_tree: &ExprTree,
        receiver_local: Option<LocalId>,
        name: &str,
        name_span: Span,
        args: &[ExprTree],
        span: Span,
    ) -> Result<TExpr, ()> {
        let Some((slot, declaring, index)) = self.res.vtable_slot(trait_def, name) else {
            let trait_name = self.res.trait_name(self.store, trait_def);
            self.diags.error(
                Code::NO_METHOD,
                name_span,
                format!("no method named `{name}` found for `dyn {trait_name}` in the current scope"),
            );
            return Err(());
        };
        let Some(method) = self.res.trait_method(declaring, index).cloned() else {
            self.diags.error(
                Code::NO_METHOD,
                name_span,
                format!("no method named `{name}` found for `dyn {}` in the current scope", self.res.trait_name(self.store, trait_def)),
            );
            return Err(());
        };
        // A `&mut self` method needs a receiver that may be written through. A
        // borrowed object carries that in its own type; an owning one takes it from
        // the place it lives in, exactly as a `Box<T>` receiver does.
        if matches!(method.receiver, Some(busty_syntax::ReceiverKind::Value)) {
            let object = self.shown(receiver.ty);
            self.diags.error(
                Code::DYNAMIC_SIZE_MOVE,
                name_span,
                format!("cannot move a value of type `{object}`: `{name}` takes `self`, and the size of a trait object cannot be statically determined"),
            );
            return Err(());
        }
        // The receiver is an autoref borrow, so a value already moved out cannot
        // be borrowed: rustc's E0382, the same rule the same call on a concrete
        // receiver follows.
        if let Some(local) = receiver_local {
            self.use_place(local, span)?;
        }
        if matches!(method.receiver, Some(busty_syntax::ReceiverKind::MutRef)) {
            match owned {
                false if !mutable => {
                    self.diags.error(
                        Code::BORROW_AS_MUTABLE,
                        span,
                        format!("cannot borrow the receiver as mutable, as it is behind a `&` reference: `{name}` takes `&mut self`"),
                    );
                    return Err(());
                }
                true => {
                    if receiver_local.is_some() && self.is_place(receiver_tree) {
                        let (place, _) = self.check_place(receiver_tree)?;
                        self.check_place_can_write(&place, span, true)?;
                    }
                }
                false => {}
            }
        }
        let declared = FnSig { params: method.params.clone(), ret: method.ret };
        let checked = self.check_args(&declared, args, span, &[])?;
        // The signature the call is made at is interned here, while the trait's
        // declaration is in hand: a table slot is an address, and the type it is
        // called through is a fact about the trait and not about the object.
        let sig = self.store.intern_fn_ptr(declared);
        Ok(TExpr {
            ty: method.ret,
            span,
            kind: TExprKind::DynCall { receiver: Box::new(receiver), trait_def, slot, sig, args: checked },
        })
    }

    /// A closure's signature against the `Fn(..)` bound it is passed to: the bound is
    /// what the value is held to, so unifying it settles a return type the closure's
    /// tail left open rather than leaving it at the fallback width.
    fn apply_call_hint(&mut self, ty: Ty, hint: &FnSig) {
        let Ty::Closure(id) = self.representative(ty) else { return };
        let Some(have) = self.store.closures.get(id as usize).map(|row| row.sig.clone()) else { return };
        if have.params.len() != hint.params.len() {
            return;
        }
        let mut params = Vec::with_capacity(have.params.len());
        for (found, want) in have.params.iter().zip(hint.params.iter()) {
            self.unify(*found, *want);
            params.push(self.representative(*found));
        }
        self.unify(have.ret, hint.ret);
        let ret = self.representative(have.ret);
        if let Some(row) = self.store.closures.get_mut(id as usize) {
            row.sig = FnSig { params, ret };
        }
    }

    /// The one coercion this layer has: a `&mut T` where a `&T` is expected, which
    /// is the reborrow every method taking `&self` needs and which can never change
    /// what the program means.
    fn coerce(&mut self, span: Span, expected: Ty, found: TExpr) -> Result<TExpr, ()> {
        // Where rustc writes `impl AsRef<OsStr>` or `impl AsRef<Path>`, this build
        // writes a `&str`: an `OsString`, an `OsStr`, a `Path`, a `PathBuf` or a
        // `String`, by value or behind a reference, passes where a `&str` is wanted
        // and becomes a view of its own bytes. That is what lets `Path::new(&out_dir)`
        // and `Command::new(os_string)` be the calls rustc compiles.
        // A `String` (or a text type behind a reference) where `&[u8]` is
        // wanted: rustc's `fs::write` takes `AsRef<[u8]>`, and serde's build
        // script writes a `String` that way. A text view is the same two
        // words a byte slice is, so the view is retyped, never copied.
        if matches!(self.representative(expected), Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false }) {
            if self.representative(found.ty) == Ty::String || self.is_text_ty(found.ty) {
                if let Some(view) = self.text_view(span, found.clone()) {
                    return Ok(TExpr { ty: expected, ..view });
                }
            }
        }
        if self.representative(expected) == Ty::Str {
            if let Some(view) = self.text_view(span, found.clone()) {
                return Ok(view);
            }
            // A type whose own `impl Deref` binds `Target = str` answers a `&str`
            // position with its `deref` call — the coercion is the resolved row's,
            // not a list of types this compiler knows by name. A `&T` reads through
            // its own reference: the deref row is keyed by `T`.
            let source = match self.representative(found.ty) {
                Ty::Ref { def, .. } => Ty::Adt(def),
                Ty::AppRef { app, .. } => Ty::App(app),
                other => other,
            };
            if let Some((call, target)) = self.deref_call(found.clone(), source, span, false) {
                if target == Ty::Str || self.representative(call.ty) == Ty::Str {
                    return Ok(call);
                }
            }
        }
        // `&OsString` where a `&OsStr` is wanted, and `&PathBuf` where a `&Path`
        // is: rustc's `Deref` impls, which this build does not declare. All four
        // text types have one layout — a single `String` — so the borrow is the
        // same pointer and only its type changes.
        if let (Ty::Ref { def: want, mutable: false }, Ty::Ref { def: got, mutable: false }) =
            (self.representative(expected), self.representative(found.ty))
        {
            let borrowed = self.store.prelude.is_some_and(|prelude| {
                (want == prelude.os_str && got == prelude.os_string) || (want == prelude.path && got == prelude.path_buf)
            });
            if borrowed {
                return Ok(TExpr { ty: expected, ..found });
            }
        }
        match (self.representative(expected), self.representative(found.ty)) {
            (Ty::Ref { def: want, mutable: false }, Ty::Ref { def: got, mutable: true }) if want == got => {
                Ok(TExpr { ty: Ty::Ref { def: got, mutable: false }, ..found })
            }
            // A function item and a closure that captured nothing coerce to a
            // function pointer: the value is already the address, and a closure
            // that captures keeps an environment a pointer has nowhere to put.
            (Ty::FnPtr(_), Ty::FnItem(_)) => {
                Ok(TExpr { ty: expected, kind: TExprKind::CoerceFnPtr(Box::new(found)), span })
            }
            (Ty::FnPtr(_), Ty::Closure(id)) if self.store.closures.get(id as usize).is_some_and(|row| row.captures.is_empty()) => {
                Ok(TExpr { ty: expected, kind: TExprKind::CoerceFnPtr(Box::new(found)), span })
            }
            (Ty::FnPtr(_), Ty::Closure(_)) => {
                self.diags.error(
                    Code::TYPE_MISMATCH,
                    span,
                    "mismatched types: a closure that captures its environment cannot be used as a function pointer",
                );
                Err(())
            }
            // `&mut [T]` where `&[T]` is wanted: the fat pointer is the same two
            // words and mutability is the type's word, not the value's — a
            // buffer handed to a reader (`slice_buffer_to_str(buf, …)` in
            // `itoa`, whose `buf` arrives `&mut`).
            (Ty::Slice { elem: want, mutable: false }, Ty::Slice { elem: got, mutable: true }) if want == got => {
                Ok(TExpr { ty: expected, ..found })
            }
            // `&[T; N]` / `&mut [T; N]` where `&[T]` is wanted: a written array
            // reference is one word over the array (a `RefTo`), a slice is two,
            // so this is a real conversion — the `MakeSlice` a bare `&arr`
            // already builds, taken from the place the value names.
            (Ty::Slice { elem: want, mutable: false }, Ty::RefTo { pointee, mutable: _ }) => {
                let pointee = self.representative(self.store.pointee_of(pointee).unwrap_or(Ty::Unit));
                match pointee {
                    Ty::Array { elem: got, len } if got == want => {
                        let place = match &found.kind {
                            TExprKind::Local(local) => TPlace {
                                local: *local,
                                projections: vec![TProjection::Deref],
                            },
                            TExprKind::Read { place } => {
                                let mut place = place.clone();
                                place.projections.push(TProjection::Deref);
                                place
                            }
                            TExprKind::Borrow { place, .. } => place.clone(),
                            _ => return self.mismatch(span, expected, self.representative(found.ty)),
                        };
                        Ok(TExpr {
                            ty: expected,
                            span,
                            kind: TExprKind::MakeSlice { place, mutable: false, elem: want, len },
                        })
                    }
                    _ => Ok(found),
                }
            }
            // A `&str` is the same two words a `&[u8]` slice is, so it passes where
            // a slice of bytes is wanted: `core::fmt`'s own `write_str` takes the
            // bytes, and a literal is source's way of writing them.
            (Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false }, Ty::Str) => {
                Ok(TExpr { ty: expected, ..found })
            }
            // A reference passes where a raw pointer to its pointee is wanted
            // (`read_at(&x)` for `p: *const u8`): one word either way, and the
            // element is the pointee's own.
            (Ty::RawPtr { elem: want, .. }, Ty::PrimRef { elem: got, .. }) if want == got => {
                Ok(TExpr { ty: expected, ..found })
            }
            (Ty::RawPtr { elem: want, .. }, Ty::RefTo { pointee, .. }) => {
                match self.store.pointee_of(pointee).map(|ty| ElemTy::of(self.representative(ty))) {
                    Some(Some(got)) if got == want => Ok(TExpr { ty: expected, ..found }),
                    _ => self.mismatch(span, expected, self.representative(found.ty)),
                }
            }
            (Ty::RawPtr { elem: want, .. }, Ty::Ref { def, .. }) if ElemTy::of(Ty::Adt(def)) == Some(want) => {
                Ok(TExpr { ty: expected, ..found })
            }
            (Ty::Ptr(want), Ty::RefTo { pointee: got, .. }) if want == got => {
                Ok(TExpr { ty: expected, ..found })
            }
            // Unsize to a trait object: `&C` and `Box<C>` become a fat pointer
            // whose second word is the vtable for `C`. The concrete type is read
            // here only to refuse a `C` that does not implement the trait; which
            // table the value gets is the finaliser's choice, made once the
            // instantiation settles what `C` is.
            (
                Ty::Dyn { def: trait_def, mutable: want_mut, owned: want_owned },
                Ty::Ref { def: concrete, mutable: got_mut },
            ) if !want_owned && (!want_mut || got_mut) => {
                self.unsize(found, trait_def, Ty::Adt(concrete), expected, span)
            }
            (Ty::Dyn { def: trait_def, owned: true, .. }, Ty::Box(id)) => {
                let Some(concrete) = self.store.pointee_of(id) else { return Ok(found) };
                self.unsize(found, trait_def, concrete, expected, span)
            }
            // Anything else where a trait object is expected is not a coercion:
            // only a `&T`, a `&mut T` or a `Box<T>` of a type with an `impl` in
            // scope becomes an object, and the two arms above are the whole list.
            // A value of another type is rustc's E0308 here, not a value the
            // backend is handed and cannot build a table for.
            (Ty::Dyn { .. }, got) => {
                // A struct literal's type is an open application while a body's
                // inference is open, so it is settled before the message names it.
                let got = self.settle_app(got, span);
                if matches!(got, Ty::Dyn { .. } | Ty::Never) {
                    return Ok(TExpr { ty: expected, ..found });
                }
                self.mismatch(span, expected, got)
            }
            _ => Ok(found),
        }
    }

    /// The one unsizing coercion: a value of `concrete` becomes a `dyn` object,
    /// provided the concrete type implements the trait and is one whose table this
    /// build can build.
    fn unsize(&mut self, found: TExpr, trait_def: DefId, concrete: Ty, expected: Ty, span: Span) -> Result<TExpr, ()> {
        // The object-safety rule is re-read here rather than trusted from the
        // signature pass: a `trait`'s methods are registered after the signatures
        // that name it, so a signature alone can be read while the trait's rows are
        // still empty. This is the point where an object is actually built, and a
        // table for a trait whose method takes `self` by value would dispatch a
        // pointer where a value is called for.
        if let Some((code, reason)) = self.res.object_safety_violation(self.store, trait_def) {
            self.diags.error(
                code,
                span,
                format!("the trait `{}` cannot be made into an object: {reason}", self.res.trait_name(self.store, trait_def)),
            );
            return Err(());
        }
        let concrete = self.representative(concrete);
        let Ty::Adt(def) = concrete else {
            refusal(
                self.diags,
                span,
                &format!("a `{}` as a trait object (only a struct or an enum this crate declares has a vtable here)", self.shown(concrete)),
            );
            return Err(());
        };
        if !self.res.implements(concrete, trait_def) {
            let trait_name = self.res.trait_name(self.store, trait_def);
            let ty_name = self.shown(concrete);
            self.diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                span,
                format!("the trait bound `{ty_name}: {trait_name}` is not satisfied: `{ty_name}` needs an `impl {trait_name}` before it can be a `dyn {trait_name}`"),
            );
            return Err(());
        }
        // The object also needs every supertrait's impl, because the table holds
        // their methods too. Asking `impl_method` for each one here is what turns a
        // missing `impl Display` into a refusal at the coercion rather than into a
        // vtable entry that names nothing.
        for (declaring, index) in self.res.vtable_methods(trait_def) {
            let Some(method) = self.res.trait_method(declaring, index).cloned() else { continue };
            if self.res.impl_method(concrete, declaring, &method.name).is_none() {
                let trait_name = self.res.trait_name(self.store, declaring);
                let ty_name = self.shown(concrete);
                self.diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    span,
                    format!("the trait bound `{ty_name}: {trait_name}` is not satisfied: `dyn {}` carries `{trait_name}::{}` in its vtable",
                        self.res.trait_name(self.store, trait_def), method.name),
                );
                return Err(());
            }
        }
        let _ = def;
        Ok(TExpr { ty: expected, kind: TExprKind::MakeDyn { value: Box::new(found), trait_def, vtable: NO_VTABLE }, span })
    }

    /// Whether `def` is one of the four text types `std::ffi` and `std::path`
    /// declare: `OsString`, `OsStr`, `Path`, `PathBuf`.
    fn is_text_def(&self, def: DefId) -> bool {
        self.store.prelude.is_some_and(|prelude| {
            def == prelude.os_string || def == prelude.os_str || def == prelude.path || def == prelude.path_buf
        })
    }

    fn is_text_ty(&self, ty: Ty) -> bool {
        match self.representative(ty) {
            Ty::Adt(def) => self.is_text_def(def),
            Ty::Ref { def, .. } => self.is_text_def(def),
            _ => false,
        }
    }

    /// A `&str` view of a value of one of the text types — or of a `String`, or of
    /// a `&str` itself, which is already one. `None` is a type that has no text to
    /// show, and the caller's own refusal is what reports it.
    fn text_view(&mut self, span: Span, found: TExpr) -> Option<TExpr> {
        // A value in a place is read, not moved: rustc's `PartialEq::eq` borrows
        // its right-hand side, and a comparison that moved a binding would make the
        // next use of it a use-after-move. Only a value with no place of its own —
        // `env::var_os(..).unwrap()`, a `format!` — is materialised.
        let place_of = |found: &TExpr| -> Option<TPlace> {
            match &found.kind {
                TExprKind::Local(local) => Some(TPlace { local: *local, projections: Vec::new() }),
                TExprKind::Read { place } => Some(place.clone()),
                _ => None,
            }
        };
        match self.representative(found.ty) {
            Ty::Str => Some(found),
            Ty::String => match place_of(&found) {
                Some(place) => Some(TExpr { ty: Ty::Str, span, kind: TExprKind::StringView { base: place, bytes: false } }),
                None => Some(TExpr {
                    ty: Ty::Str,
                    span,
                    kind: TExprKind::StrViewOf { value: Box::new(found), field: None },
                }),
            },
            Ty::Adt(def) if self.is_text_def(def) => match place_of(&found) {
                Some(mut place) => {
                    place.projections.push(TProjection::Field(0));
                    Some(TExpr { ty: Ty::Str, span, kind: TExprKind::StringView { base: place, bytes: false } })
                }
                None => Some(TExpr {
                    ty: Ty::Str,
                    span,
                    kind: TExprKind::StrViewOf { value: Box::new(found), field: Some(0) },
                }),
            },
            Ty::Ref { def, mutable: false } if self.is_text_def(def) => {
                let mut place = match found.kind {
                    TExprKind::Borrow { place, .. } => place,
                    TExprKind::Local(local) => TPlace { local, projections: vec![TProjection::Deref] },
                    _ => return None,
                };
                place.projections.push(TProjection::Field(0));
                Some(TExpr { ty: Ty::Str, span, kind: TExprKind::StringView { base: place, bytes: false } })
            }
            _ => None,
        }
    }

    /// The number an array type's length names in a body: a literal, or an
    /// associated constant the impl for that type folded (`[u8; Self::N]`,
    /// `[u8; Prim::N]`, `[u8; <T as Trait>::N]`).
    fn array_len_of(&mut self, len: &busty_syntax::ArrayLen, span: Span) -> Option<u64> {
        use busty_syntax::ArrayLen;
        let (self_src, trait_path, name) = match len {
            ArrayLen::Lit(value) => return Some(*value),
            // A template's field type is lowered by registration and reaches a body
            // already substituted, so a length that is still a parameter here was
            // written in the body itself: `let a: [u64; N]` inside the item that
            // declares `N`. Naming it is better than folding it to a number that
            // only one instantiation would have.
            ArrayLen::Param(name) => {
                // A bare name is a const parameter of the item or a module-level
                // constant, and only the scope can say which. One that folds as a
                // constant is a constant.
                match busty_resolve::array_len_segments(self.store, self.res, self.module, std::slice::from_ref(name)) {
                    busty_resolve::LenFold::Value(value) => return Some(value),
                    _ => {}
                }
                refusal(
                    self.diags,
                    span,
                    &format!("an array length that is the const parameter `{name}` written in a body (`[T; {name}]` here): the length is known per instantiation, and a body annotation this build does not fold"),
                );
                return None;
            }
            // The same folder registration uses, so an annotation and a field type
            // read one constant the same way.
            ArrayLen::Expr(expr) => {
                return match busty_resolve::array_len_value(self.store, self.res, self.module, expr) {
                    busty_resolve::LenFold::Value(value) => Some(value),
                    busty_resolve::LenFold::Refused(reason) => {
                        refusal(
                            self.diags,
                            span,
                            &format!(
                                "an array length that is not an integer this build folds (`{}`; {reason})",
                                len.describe()
                            ),
                        );
                        None
                    }
                    // Registration read every constant before any body was checked,
                    // so a name that is a constant and still has no value is a
                    // constant this checker cannot read at all.
                    busty_resolve::LenFold::Waiting => {
                        refusal(
                            self.diags,
                            span,
                            &format!(
                                "an array length that is not an integer this build folds (`{}`): it names a `const` with no value this build reads",
                                len.describe()
                            ),
                        );
                        None
                    }
                };
            }
            ArrayLen::Assoc { self_ty, trait_path, name } => {
                // A module-headed path is a module-level constant, read the way a
                // constant expression is; the associated-constant reading is what a
                // type-headed one gets.
                if trait_path.is_none() {
                    if let busty_syntax::TySrc::Named(head) = self_ty.as_ref() {
                        if head != "Self" && self.res.lookup_module(self.store, self.module, head).is_some() {
                            let segments = vec![head.clone(), name.clone()];
                            return match busty_resolve::array_len_segments(self.store, self.res, self.module, &segments) {
                                busty_resolve::LenFold::Value(value) => Some(value),
                                busty_resolve::LenFold::Refused(reason) => {
                                    refusal(
                                        self.diags,
                                        span,
                                        &format!(
                                            "an array length that is not an integer this build folds (`{}`; {reason})",
                                            len.describe()
                                        ),
                                    );
                                    None
                                }
                                busty_resolve::LenFold::Waiting => None,
                            };
                        }
                    }
                }
                (self_ty.as_ref(), trait_path.as_deref(), name)
            }
        };
        // A parameter's constant is not a value at the item's definition, and rustc
        // refuses the shape ("generic parameters may not be used in const
        // operations") even though this checker knows what the parameter stands for
        // at each instantiation.
        if let busty_syntax::TySrc::Named(head) = self_src {
            if self.names_type_param(head) {
                refusal(
                    self.diags,
                    span,
                    &format!("an array length that reads the associated constant `{name}` of a generic parameter (`[_; {head}::{name}]`): a generic parameter may not be used in a const operation"),
                );
                return None;
            }
        }
        let base = self.ty_of(self_src, span)?;
        let trait_def = match trait_path {
            Some(path) => {
                let Some(trait_def) = self.res.trait_path(self.store, self.module, &path.join("::")) else {
                    self.diags.error(
                        Code::TRAIT_NOT_FOUND,
                        span,
                        format!("cannot find trait `{}` in this scope", path.join("::")),
                    );
                    return None;
                };
                Some(trait_def)
            }
            None => None,
        };
        self.assoc_const_len_of(base, trait_def, name, &len.describe(), span)
    }

    /// The value a repeat length's `Head::NAME` names when `Head` is a type: an
    /// associated constant of `Self`, of a parameter's bound, of a primitive or of
    /// a struct this crate declares.
    fn repeat_assoc_len(&mut self, head: &str, name: &str, segments: &[String], len_span: Span) -> Result<i128, ()> {
        let base = match head {
            "Self" => self.self_ty,
            other => self.param_ty(other).or_else(|| primitive_ty(other)),
        }
        .or_else(|| self.try_type_path(&segments[..1], len_span).map(Ty::Adt));
        let Some(base) = base else {
            self.type_path_of(&segments[..1], len_span);
            return Err(());
        };
        match self.assoc_const_len_of(base, None, name, &segments.join("::"), len_span) {
            Some(value) => Ok(value as i128),
            None => Err(()),
        }
    }

    /// The value an associated constant names, read as an array or repeat length.
    /// Every way it can fail — no impl provides it, two do, its type is not a
    /// number, its value is negative — is one coded diagnostic here, because a
    /// length that is not a number has no array to check.
    fn assoc_const_len_of(
        &mut self,
        base: Ty,
        trait_def: Option<DefId>,
        name: &str,
        written: &str,
        span: Span,
    ) -> Option<u64> {
        let candidates: Vec<(Option<DefId>, Ty, ModuleId, busty_resolve::ConstInit)> = match trait_def {
            Some(trait_def) => self.res.const_in_trait(base, trait_def, name),
            None => self.res.const_candidates(base, name),
        }
        .into_iter()
        .map(|constant| (constant.trait_def, constant.ty, constant.module, constant.init.clone()))
        .collect();
        let mut owners: Vec<Option<DefId>> = candidates.iter().map(|(owner, _, _, _)| *owner).collect();
        owners.sort_unstable();
        owners.dedup();
        if candidates.len() > 1 && owners.len() > 1 {
            self.diags.error(
                Code::MULTIPLE_APPLICABLE,
                span,
                format!("multiple applicable items in scope: `{written}` is defined by more than one trait"),
            );
            return None;
        }
        if candidates.len() > 1 {
            self.diags.error(
                Code::AMBIGUOUS_SELF_TYPE,
                span,
                format!("type annotations needed: `{written}` is defined by more than one impl"),
            );
            return None;
        }
        let Some((_, const_ty, module, init)) = candidates.first().cloned() else {
            self.diags.error(
                Code::NO_METHOD,
                span,
                format!(
                    "no associated function or constant named `{name}` found for type `{}` in the current scope",
                    self.shown(base)
                ),
            );
            return None;
        };
        // A length is asked for before anything is built, so an initialiser that did
        // not fold is folded here rather than inlined: a length that is not known at
        // compile time has no array to check.
        let value = match init {
            busty_resolve::ConstInit::Scalar(value) => Some(value),
            busty_resolve::ConstInit::Inlined(expr) => {
                match busty_resolve::const_scalar_value(self.store, self.res, module, &expr) {
                    busty_resolve::ScalarFold::Int(value) => Some(busty_resolve::ConstVal::Int(value)),
                    busty_resolve::ScalarFold::Bool(value) => Some(busty_resolve::ConstVal::Bool(value)),
                    busty_resolve::ScalarFold::Unit | busty_resolve::ScalarFold::Waiting | busty_resolve::ScalarFold::Refused(_) => None,
                }
            }
        };
        match value {
            Some(busty_resolve::ConstVal::Int(value)) if value >= 0 => Some(value as u64),
            Some(busty_resolve::ConstVal::Int(_)) => {
                self.diags.error(Code::LITERAL_OUT_OF_RANGE, span, format!("a negative length (`{written}`)"));
                None
            }
            Some(busty_resolve::ConstVal::Bool(_)) => {
                self.diags.error(
                    Code::TYPE_MISMATCH,
                    span,
                    format!("mismatched types: a length is a `usize`, and `{written}` is `bool`"),
                );
                None
            }
            Some(busty_resolve::ConstVal::Float(_)) => {
                self.diags.error(
                    Code::TYPE_MISMATCH,
                    span,
                    format!("mismatched types: a length is a `usize`, and `{written}` is a float"),
                );
                None
            }
            // An initialiser that is not a number at all: a variant, a struct, a
            // tuple. Its declared type is what the error names.
            None => {
                self.diags.error(
                    Code::TYPE_MISMATCH,
                    span,
                    format!("mismatched types: a length is a `usize`, and `{written}` is `{}`", self.shown(const_ty)),
                );
                None
            }
        }
    }

    /// Whether `name` is one of the generic parameters of the item this body
    /// belongs to: the written spelling of a length that rustc refuses whatever the
    /// instantiation makes of it.
    fn names_type_param(&self, name: &str) -> bool {
        self.res.params(self.param_owner).iter().any(|param| param.name == name)
    }

    /// The variant index of `name` in `def`, if `def` is an enum with that variant.
    fn variant_of(&self, def: DefId, name: &str) -> Option<u32> {
        let adt = self.res.adt(def)?;
        if adt.kind != AdtKind::Enum {
            return None;
        }
        adt.variants.iter().position(|variant| variant.name == name).map(|i| i as u32)
    }

    /// The value of an associated constant read through a type: `Point::N`,
    /// `Self::N`, `u8::N`, `I::N`, `<T as Trait>::N`. `trait_def` is the trait a
    /// qualified path fixed; an unqualified one searches every bound.
    ///
    /// `Ok(None)` means no constant of that name is in scope, which is the
    /// caller's diagnostic to choose; `Err` means ambiguity was reported here.
    fn assoc_const_read(
        &mut self,
        base: Ty,
        trait_def: Option<DefId>,
        name: &str,
        written: &str,
        span: Span,
    ) -> Result<Option<TExpr>, ()> {
        let candidates: Vec<(Option<DefId>, Ty, ModuleId, busty_resolve::ConstInit)> = match trait_def {
            Some(trait_def) => self.res.const_in_trait(base, trait_def, name),
            None => self.res.const_candidates(base, name),
        }
        .into_iter()
        .map(|constant| (constant.trait_def, constant.ty, constant.module, constant.init.clone()))
        .collect();
        let mut owners: Vec<Option<DefId>> = candidates.iter().map(|(owner, _, _, _)| *owner).collect();
        owners.sort_unstable();
        owners.dedup();
        if candidates.len() > 1 && owners.len() > 1 {
            self.diags.error(
                Code::MULTIPLE_APPLICABLE,
                span,
                format!("multiple applicable items in scope: `{written}` is defined by more than one trait"),
            );
            return Err(());
        }
        if candidates.len() > 1 {
            // Two impls provide this constant and the path names neither: that is
            // rustc's E0283, not the first one written.
            self.diags.error(
                Code::AMBIGUOUS_SELF_TYPE,
                span,
                format!("type annotations needed: `{written}` is defined by more than one impl"),
            );
            return Err(());
        }
        let Some((_, ty, module, init)) = candidates.first().cloned() else {
            return Ok(None);
        };
        let kind = match init {
            busty_resolve::ConstInit::Scalar(value) => match value {
                busty_resolve::ConstVal::Int(value) => TExprKind::Int(value),
                busty_resolve::ConstVal::Float(value) => TExprKind::Float(value),
                busty_resolve::ConstVal::Bool(value) => TExprKind::Bool(value),
            },
            // An aggregate has nothing to fold, so it is built here, in the module
            // and under the `Self` its impl was written with: that is what makes
            // `Op::Caret` or `Req { comparators: Vec::new() }` a value at the read.
            busty_resolve::ConstInit::Inlined(expr) => {
                let key = (base, trait_def, name.to_owned());
                if self.expanding_assoc_consts.iter().any(|seen| *seen == key) {
                    self.diags.error(
                        Code::UNSUPPORTED,
                        span,
                        format!("a constant whose value depends on itself (`{written}`)"),
                    );
                    return Err(());
                }
                self.expanding_assoc_consts.push(key);
                let outer_module = std::mem::replace(&mut self.module, module);
                let outer_self = self.self_ty.replace(base);
                let outer_const = std::mem::replace(&mut self.in_const, true);
                let checked = self.check_expr(&expr, Some(ty));
                self.in_const = outer_const;
                self.self_ty = outer_self;
                self.module = outer_module;
                self.expanding_assoc_consts.pop();
                let checked = checked?;
                // A constant is a value, not a body: rustc's E0015 refuses an
                // initialiser that runs code, and this build names what it runs
                // rather than calling it at every read.
                if let Some(what) = not_constant(&checked) {
                    self.diags.error(
                        Code::UNSUPPORTED,
                        span,
                        format!("constant expression required: `{written}` is initialised with {what}"),
                    );
                    return Err(());
                }
                // Built inline at the read, which is a copy of the constant's value:
                // two reads are two values, so a write to one is not seen by the
                // other. A constant's `let` cannot be hoisted here — the body's
                // presets are written before its code is checked — and building the
                // value at the read is the same value rustc's copy is.
                checked.kind
            }
        };
        Ok(Some(TExpr { ty, span, kind }))
    }

    /// `Point::new(…)` or `Shape::Circle(…)`: an associated item reached through a
    /// type. `self_ty` is the type the path names, which may be a template with its
    /// arguments still open — that is what makes `Pair::new(1, 2)` an inference.
    /// `Trait::method(receiver, …)`: a trait named as the qualifier, dispatched
    /// on the first argument's type like rustc's UFCS. The receiver is checked
    /// first because it alone says which impl answers; the rest of the call is
    /// the ordinary method call's, receiver autoref included.
    fn check_trait_qualified_call(
        &mut self,
        trait_def: DefId,
        item: &str,
        callee_span: Span,
        args: &[ExprTree],
        hint: Option<Ty>,
        span: Span,
    ) -> Result<TExpr, ()> {
        let trait_name = self.res.trait_name(self.store, trait_def).to_owned();
        let Some(decl) = self.res.trait_of(trait_def).and_then(|row| row.methods.iter().find(|m| m.name == item).cloned()) else {
            self.diags.error(
                Code::NO_METHOD,
                callee_span,
                format!("no function or associated item named `{item}` found for trait `{trait_name}` in the current scope"),
            );
            return Err(());
        };
        let Some(receiver_kind) = decl.receiver else {
            refusal(
                self.diags,
                callee_span,
                &format!("an associated function of trait `{trait_name}` called without a self type (`{trait_name}::{item}(…)` names no receiver type)"),
            );
            return Err(());
        };
        let Some((receiver_arg, rest)) = args.split_first() else {
            self.diags.error(
                Code::WRONG_ARG_COUNT,
                callee_span,
                format!("`{trait_name}::{item}` takes a receiver but no argument was supplied"),
            );
            return Err(());
        };
        let receiver_expr = self.check_expr(receiver_arg, None)?;
        let receiver_ty = self.representative(receiver_expr.ty);
        let Some((callee, inst)) = self.res.impl_method(receiver_ty, trait_def, item) else {
            self.diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                callee_span,
                format!(
                    "the trait bound `{}: {trait_name}` is not satisfied: `{trait_name}::{item}` has no impl for it",
                    self.shown(receiver_ty)
                ),
            );
            return Err(());
        };
        let Some(found) = self.res.methods.iter().find(|method| method.def == callee).cloned() else {
            return Err(());
        };
        let shape = self.shape_of_sig(&found.sig, &inst);
        // The receiver borrows the way the declared receiver says, exactly as a
        // method call's does; a receiver already written as that reference is
        // taken as it stands.
        let already_ref = matches!(
            receiver_ty,
            Ty::Ref { .. } | Ty::AppRef { .. } | Ty::PrimRef { .. } | Ty::RefTo { .. }
        );
        let autoref = match (receiver_kind, already_ref) {
            (busty_syntax::ReceiverKind::Value, _) => None,
            (busty_syntax::ReceiverKind::Ref, true) => None,
            (busty_syntax::ReceiverKind::Ref, false) => Some(false),
            (busty_syntax::ReceiverKind::MutRef, true) => None,
            (busty_syntax::ReceiverKind::MutRef, false) => {
                if self.is_place(receiver_arg) {
                    let (place, _) = self.check_place(receiver_arg)?;
                    self.check_place_can_write(&place, span, false)?;
                }
                Some(true)
            }
        };
        let args_sig = FnSig {
            params: shape.params.iter().skip(1).copied().collect(),
            ret: shape.ret,
        };
        let checked = self.check_args(&args_sig, rest, span, &[])?;
        self.check_own_bounds(&found, &inst, span)?;
        if let Some(id) = self.res.builtins.methods.get(&callee).copied() {
            let ty = self.expect(span, shape.ret, hint)?;
            return Ok(TExpr {
                ty,
                span,
                kind: TExprKind::Intrinsic { id, receiver: Some(Box::new(receiver_expr)), args: checked },
            });
        }
        let ty = self.expect(span, shape.ret, hint)?;
        Ok(TExpr {
            ty,
            span,
            kind: TExprKind::MethodCall { callee, inst, receiver: Box::new(receiver_expr), autoref, args: checked },
        })
    }

    fn check_assoc_on(
        &mut self,
        self_ty: Ty,
        type_name: &str,
        item: &str,
        callee_span: Span,
        args: &[ExprTree],
        hint: Option<Ty>,
        span: Span,
    ) -> Result<TExpr, ()> {
        // A variant belongs to a struct or an enum; a primitive has none, and its
        // associated functions are trait impls like any other type's.
        if let Some((def, inst)) = self.decompose(self_ty) {
            if let Some(variant) = self.variant_of(def, item) {
                return self.check_variant_ctor(def, inst, variant, args, hint, span);
            }
        }
        // `Unsigned::fmt(self, buf)`: the qualifier names a trait, not a type.
        // rustc reads the first argument as the receiver and dispatches the
        // trait's method on its type — the shape the `Sealed::write` impls are
        // built from (`Unsigned::fmt(self, buf)` in `itoa`).
        if let Some((def, _)) = self.decompose(self_ty) {
            if self.res.trait_of(def).is_some() {
                return self.check_trait_qualified_call(def, item, callee_span, args, hint, span);
            }
        }
        // `f32::from_bits(x)` / `f64::from_bits(x)`: the inverse of `to_bits`,
        // a bitcast from the pattern width the float owns.
        if item == "from_bits" && args.len() == 1 {
            if let Ty::Float(float) = self.representative(self_ty) {
                let bits_ty = Ty::Int(float.int_ty());
                let value = self.check_expr(&args[0], Some(bits_ty))?;
                let value = self.coerce(span, bits_ty, value)?;
                let ty = self.expect(span, Ty::Float(float), hint)?;
                return Ok(TExpr { ty, span, kind: TExprKind::FloatFromBits { value: Box::new(value), float } });
            }
        }
        // `char::from_u32(x)`: a scalar value out of a number, `None` outside
        // the scalar range and in the surrogate gap.
        if item == "from_u32" && args.len() == 1 && self.representative(self_ty) == Ty::Char {
            let value = self.check_expr(&args[0], Some(Ty::Int(IntTy::U32)))?;
            let value = self.coerce(span, Ty::Int(IntTy::U32), value)?;
            return self.char_from_u32(value, span);
        }
        // `u128::from(x)`: the primitive `From` conversions are core's own
        // widening table, and no floor impl spells them one by one. A pair in
        // the table is a value-preserving cast, so the call is that cast; a
        // pair outside it keeps the trait lookup's refusal below.
        if item == "from" && args.len() == 1 {
            if let Ty::Int(dst) = self.representative(self_ty) {
                let value = self.check_expr(&args[0], None)?;
                if let Ty::Int(src) = self.representative(value.ty) {
                    if primitive_from(src, dst) {
                        let value = self.coerce(span, Ty::Int(src), value)?;
                        let ty = self.expect(span, Ty::Int(dst), hint)?;
                        return Ok(TExpr {
                            ty,
                            span,
                            kind: TExprKind::Cast { value: Box::new(value), to: Ty::Int(dst) },
                        });
                    }
                }
            }
        }
        // An associated function is a candidate with no receiver; a method reached
        // through `::` is rustc's "it is a method and needs a receiver".
        let (method, _) = match self.applicable_method(self_ty, item, callee_span, false) {
            Lookup::Found(method, inst) => (method, inst),
            Lookup::Ambiguous(undetermined) => {
                // The written arguments can still pick one: rustc resolves the call
                // by the impl whose signature they satisfy.
                let fitting = self.candidates_by_args(self_ty, item, args, callee_span, false);
                // More than one trait provides this name to this type, and rustc
                // says so whatever the arguments fit: the item is ambiguous before
                // the call is even checked.
                let mut traits: Vec<Option<DefId>> = self
                    .res
                    .candidates(self_ty, item)
                    .iter()
                    .filter(|method| method.receiver.is_none())
                    .map(|method| method.trait_def)
                    .collect();
                traits.sort_unstable();
                traits.dedup();
                match (traits.len(), fitting.len()) {
                    (1, 1) => (fitting.into_iter().next().expect("one fitting candidate"), Vec::new()),
                    _ => {
                        let (code, message) = if undetermined && traits.len() <= 1 && traits.first().is_some_and(|t| t.is_some()) {
                            (
                                Code::AMBIGUOUS_SELF_TYPE,
                                format!("type annotations needed: `{type_name}::{item}` names more than one impl and nothing here picks one"),
                            )
                        } else {
                            (
                                Code::MULTIPLE_APPLICABLE,
                                format!("multiple applicable items in scope: `{item}` is defined by more than one impl of `{type_name}`"),
                            )
                        };
                        self.diags.error(code, callee_span, message);
                        return Err(());
                    }
                }
            }
            Lookup::Missing => {
            // An associated constant used as a call is not callable, and a name
            // that is not there is rustc's E0599 either way.
            if self.res.const_by_name(self_ty, item).is_some() {
                self.diags.error(
                    Code::NOT_CALLABLE,
                    callee_span,
                    format!("expected function, found associated constant `{type_name}::{item}`"),
                );
                return Err(());
            }
            self.diags.error(
                Code::NO_METHOD,
                callee_span,
                format!(
                    "no function or associated item named `{item}` found for {} in the current scope",
                    self.res.type_kind_name(self_ty)
                ),
            );
            return Err(());
            }
        };
        self.require_unsafe_callee(method.def, span)?;
        if !self.res.method_visible(&method, self.module) {
            self.diags.error(Code::PRIVATE_METHOD, callee_span, format!("method `{item}` is private"));
            return Err(());
        }
        if method.receiver.is_some() {
            self.diags.error(
                Code::NO_METHOD,
                callee_span,
                format!(
                    "no function or associated item named `{item}` found for {} in the current scope: it is a method and needs a receiver",
                    self.res.type_kind_name(self_ty)
                ),
            );
            return Err(());
        }
        let inst = self.instance_of(&method, self_ty, span);
        let sig = self.shape_of_sig(&method.sig, &inst);
        let checked = self.check_args(&sig, args, span, &[])?;
        self.check_own_bounds(&method, &inst, span)?;
        if let Some(id) = self.res.builtins.methods.get(&method.def).copied() {
            return Ok(TExpr { ty: sig.ret, span, kind: TExprKind::Intrinsic { id, receiver: None, args: checked } });
        }
        Ok(TExpr { ty: sig.ret, span, kind: TExprKind::Call { callee: method.def, inst, args: checked } })
    }

    /// The method `name` on `ty` that applies, with the instantiation it is called
    /// at. A candidate applies when its self type unifies with the receiver *and*
    /// its own parameters' bounds hold for what they bound to — a blanket
    /// `impl<T: Show> Show for Wrap<T>` covers `Wrap<A>` and not `Wrap<i64>`, which
    /// is the same question coherence asks and the one rustc's selection asks.
    /// Whether a bound on `ty` itself reaches `trait_def`: `i: Integer` where
    /// `Integer: Sealed` carries `Sealed`'s methods without the trait being
    /// imported — rustc's rule for a supertrait bound, and the shape `itoa`'s
    /// `Buffer::format<I: Integer>` (`i.write(…)`) is written with.
    fn bound_reaches_trait(&self, ty: Ty, trait_def: DefId) -> bool {
        let ty = self.representative(ty);
        let reached_by = |param: &busty_resolve::GenericParam| {
            param.bounds.iter().any(|bound| self.res.implies(*bound, trait_def))
        };
        // The parameter itself, before instantiation settles it.
        let index = match ty {
            Ty::Param(index) => Some(index),
            Ty::ParamRef { index, .. } => Some(index),
            _ => None,
        };
        if let Some(index) = index {
            return self
                .res
                .params(self.param_owner)
                .get(index as usize)
                .is_some_and(reached_by);
        }
        // At an instantiation the parameter is gone and its bound is what
        // remains: `show::<W>`'s body reads `i` as the `W` the call settled,
        // but the bound that carried `Sealed`'s methods was `I: Integer`'s.
        self.res.params(self.param_owner).iter().enumerate().any(|(index, param)| {
            self.subst.get(index).is_some_and(|settled| self.representative(*settled) == ty) && reached_by(param)
        })
    }

    fn applicable_method(&mut self, ty: Ty, name: &str, span: Span, needs_receiver: bool) -> Lookup {
        let mut candidates: Vec<busty_resolve::Method> = self
            .res
            .candidates(ty, name)
            .into_iter()
            .filter(|method| method.receiver.is_some() == needs_receiver)
            // A trait's methods are candidates only where the trait is in scope:
            // rustc's rule, and the reason `hasher.finish()` needs `Hasher`
            // imported. An inherent method is always one.
            .filter(|method| match method.trait_def {
                Some(trait_def) => {
                    // The trait this body implements is in scope inside its own
                    // impl (`(self as i64).write(buf)` in `impl Sealed for
                    // isize`), as is a supertrait a bound on the receiver
                    // reaches.
                    self.res.trait_in_scope(self.store, trait_def, self.module)
                        || self.owner_trait == Some(trait_def)
                        || self.bound_reaches_trait(ty, trait_def)
                }
                None => true,
            })
            .collect();
        if candidates.is_empty() {
            return Lookup::Missing;
        }
        if self.is_bare_template(ty) {
            // A bare template name carries no arguments to settle an impl's
            // parameters with: `Outer::pick(0)` names `Outer`, and two impls of one
            // trait on two instantiations of it are then two answers. rustc refuses
            // that rather than choosing by declaration order.
            let inherent: Vec<busty_resolve::Method> = candidates.iter().filter(|m| m.trait_def.is_none()).cloned().collect();
            match inherent.len() {
                1 => {
                    let method = inherent.into_iter().next().expect("one inherent candidate");
                    let inst = self.instance_of(&method, ty, span);
                    return Lookup::Found(method, inst);
                }
                0 if candidates.len() == 1 => {
                    let method = candidates.remove(0);
                    let inst = self.instance_of(&method, ty, span);
                    return Lookup::Found(method, inst);
                }
                _ => {
                    // Whether the written arguments could have picked one: with one
                    // signature they cannot, and the self type is what is missing.
                    let same = candidates.iter().all(|method| {
                        method.sig.params == candidates[0].sig.params && method.receiver == candidates[0].receiver
                    });
                    return Lookup::Ambiguous(same);
                }
            }
        }
        let mut applies: Vec<busty_resolve::Method> = Vec::new();
        for method in candidates.drain(..) {
            let saved_generic = self.generic.clone();
            let saved_vars = self.vars.clone();
            let fits = self.candidate_fits(&method, ty, span);
            self.generic = saved_generic;
            self.vars = saved_vars;
            if fits {
                applies.push(method);
            }
        }
        // An inherent method wins over a trait method of the same name. Two trait
        // methods of different traits on one type are rustc's E0034, not a choice.
        let chosen = match applies.iter().find(|method| method.trait_def.is_none()) {
            Some(method) => method.clone(),
            None => match applies.len() {
                0 => return Lookup::Missing,
                1 => applies[0].clone(),
                _ => return Lookup::Ambiguous(false),
            },
        };
        // The winner's bindings are kept: unifying an impl's self type against the
        // receiver is also what settles an open receiver argument, so `Pair::new(3,
        // 4).sum()` dispatches at `Pair<i64>` rather than at whatever a fresh open
        // argument defaults to.
        let fits = self.candidate_fits(&chosen, ty, span);
        debug_assert!(fits, "the chosen candidate applies");
        let inst = self.instance_of(&chosen, ty, span);
        Lookup::Found(chosen, inst)
    }

    /// The one generic trait that provides every candidate `name` on `ty`, when
    /// those candidates differ only in the type arguments they were implemented at.
    fn one_generic_trait_at_args(&self, ty: Ty, name: &str) -> Option<DefId> {
        let candidates: Vec<busty_resolve::Method> = self
            .res
            .candidates(ty, name)
            .into_iter()
            .filter(|method| method.receiver.is_some())
            .collect();
        let trait_def = candidates.first()?.trait_def?;
        if candidates.len() > 1
            && candidates.iter().all(|method| method.trait_def == Some(trait_def))
            && self.res.trait_takes_args(trait_def)
        {
            return Some(trait_def);
        }
        None
    }

    /// The candidates whose parameters the written arguments fit, checked
    /// speculatively: rustc resolves `S::join(S { v: 1i64 }, …)` to the impl whose
    /// signature those arguments satisfy, so a bare type name with two impls is not
    /// automatically ambiguous. Each attempt's diagnostics and inference state are
    /// taken back, so only the winners survive.
    fn candidates_by_args(&mut self, ty: Ty, name: &str, args: &[ExprTree], span: Span, needs_receiver: bool) -> Vec<busty_resolve::Method> {
        let mut fitting = Vec::new();
        for method in self.res.candidates(ty, name) {
            if method.receiver.is_some() != needs_receiver {
                continue;
            }
            // Only a trait impl's item is reachable this way: rustc resolves a bare
            // type name through the arguments to pick a *trait* impl, and treats two
            // inherent impls of one name as E0034 whatever the arguments say.
            if method.trait_def.is_none() {
                continue;
            }
            let mark = self.diags.checkpoint();
            let saved_generic = self.generic.clone();
            let saved_vars = self.vars.clone();
            let saved_locals = self.locals.clone();
            let vars: Vec<Ty> = method.impl_params.iter().map(|_| self.fresh_generic(span)).collect();
            let shape = self.shape_of_sig(&method.sig, &vars);
            let mut ok = shape.params.len() == args.len();
            if ok {
                for (arg, param) in args.iter().zip(shape.params.iter()) {
                    if self.check_expr(arg, Some(*param)).is_err() {
                        ok = false;
                        break;
                    }
                }
            }
            self.diags.rewind(mark);
            self.generic = saved_generic;
            self.vars = saved_vars;
            self.locals = saved_locals;
            if ok {
                fitting.push(method);
            }
        }
        fitting
    }

    /// A type with every variable inside it followed: `Cell<?0>` where `?0` is
    /// `Wrap<i64>` reads as `Cell<Wrap<i64>>`, so a bound over it is a question
    /// about that type rather than about a variable.
    fn settled(&mut self, ty: Ty) -> Ty {
        match self.representative(ty) {
            Ty::App(id) => match self.res.apps.get(id as usize).map(|(d, a)| (*d, a.to_vec())) {
                Some((def, args)) => {
                    let args: Vec<Ty> = args.into_iter().map(|arg| self.settled(arg)).collect();
                    self.res.app(def, args)
                }
                None => ty,
            },
            Ty::Adt(def) => match self.res.instance(def).cloned() {
                Some(row) => {
                    let args: Vec<Ty> = row.args.iter().map(|arg| self.settled(*arg)).collect();
                    self.res.app(row.template, args)
                }
                None => ty,
            },
            Ty::Ref { def, mutable } => match self.res.instance(def).cloned() {
                Some(row) => {
                    let args: Vec<Ty> = row.args.iter().map(|arg| self.settled(*arg)).collect();
                    match self.res.app(row.template, args) {
                        Ty::App(app) => Ty::AppRef { app, mutable },
                        other => other,
                    }
                }
                None => ty,
            },
            // An address settles its pointee: `__ptr<?0>` is `__ptr<Config>` once
            // the argument is known, and two addresses of the same type are one
            // type — which is what keeps `OnceLock<Config>::get`'s return type and
            // the value its body builds the same instantiation.
            Ty::Ptr(pointee) => match self.store.pointees.get(pointee as usize).copied() {
                Some(target) => {
                    let settled = self.settled(target);
                    Ty::Ptr(self.store.intern_pointee(settled))
                }
                None => ty,
            },
            other => other,
        }
    }

    /// Whether a candidate applies to `ty`: its self type unifies with the receiver
    /// and its own parameters' bounds hold for the types they took.
    fn candidate_fits(&mut self, method: &busty_resolve::Method, ty: Ty, span: Span) -> bool {
        if method.impl_params.is_empty() {
            // An impl with no parameters is one type, and it applies to that type
            // and no other: `impl Show for Wrap<bool>` is not a candidate for a
            // `Wrap<i64>` receiver.
            return self.unify(ty, method.self_ty).is_some();
        }
        let vars: Vec<Ty> = method.impl_params.iter().map(|_| self.fresh_generic(span)).collect();
        let expected = self.res.subst_shape(&mut *self.store, method.self_ty, &vars);
        if self.unify(ty, expected).is_none() {
            return false;
        }
        let resolved: Vec<Ty> = vars.iter().map(|var| self.settled(*var)).collect();
        self.res.bounds_hold(&method.impl_params, &resolved)
    }

    /// Whether this type is a template named without its arguments — `Outer` rather
    /// than `Outer<i64>`. A concrete struct is an `Adt` too, and must not be read as
    /// something with no arguments to settle.
    fn is_bare_template(&self, ty: Ty) -> bool {
        match self.res.decompose(self.representative(ty)) {
            Some((def, args)) => args.is_empty() && !self.res.params(def).is_empty(),
            None => false,
        }
    }

    /// The instantiation arguments a call uses: one open generic per impl parameter,
    /// settled by unifying the impl's self type against the receiver. A body that
    /// names a bare template (`Outer::wrap(7)`) has nothing to settle them with, so
    /// they stay open and the written arguments settle them.
    fn instance_of(&mut self, method: &busty_resolve::Method, self_ty: Ty, span: Span) -> Vec<Ty> {
        // A method's own parameters come after the impl's, and nothing settles them
        // until the written arguments are checked against the shape built from
        // them: `self.format(7u8)` settles `I` from the argument, the way a free
        // function's parameters are settled.
        let own = method.own_params.len();
        if method.impl_params.is_empty() && own == 0 {
            return Vec::new();
        }
        let mut vars: Vec<Ty> = method.impl_params.iter().map(|_| self.fresh_generic(span)).collect();
        // No early return for a bare template: the method's own parameters are
        // open whatever the receiver is.
        if !self.is_bare_template(self_ty) {
            let expected = self.res.subst_shape(&mut *self.store, method.self_ty, &vars);
            let _ = self.unify(self_ty, expected);
        }
        vars.extend((0..own).map(|_| self.fresh_generic(span)));
        vars
    }

    /// The types a turbofish wrote for a method's own parameters, in the positions
    /// those parameters hold. A written list that is not the method's own arity is
    /// rustc's `E0107`; a list for a method that declares none is the same error
    /// from the other side.
    fn apply_written_type_args(
        &mut self,
        method: &busty_resolve::Method,
        inst: &mut [Ty],
        written: &[TySrc],
        span: Span,
    ) -> Result<(), ()> {
        if written.is_empty() {
            return Ok(());
        }
        let own = method.own_params.len();
        if written.len() != own {
            self.diags.error(
                Code::GENERIC_ARGS,
                span,
                format!(
                    "method takes {own} generic argument{} but {} generic argument{} were supplied",
                    if own == 1 { "" } else { "s" },
                    written.len(),
                    if written.len() == 1 { "" } else { "s" }
                ),
            );
            return Err(());
        }
        let start = inst.len() - own;
        for (slot, src) in (start..).zip(written.iter()) {
            let param = &method.own_params[slot - start];
            match self.arg_of(src, param, "this method", span) {
                Some(ty) => inst[slot] = ty,
                None => return Err(()),
            }
        }
        Ok(())
    }

    /// Every bound a method declares for itself, checked against the types the
    /// call settled them to. A bound over a type still open is not a failure: the
    /// body is checked per instantiation, and an instantiation still open has no
    /// answer yet.
    fn check_own_bounds(&mut self, method: &busty_resolve::Method, inst: &[Ty], span: Span) -> Result<(), ()> {
        if method.own_params.is_empty() {
            return Ok(());
        }
        let Some(start) = inst.len().checked_sub(method.own_params.len()) else { return Ok(()) };
        let settled: Vec<Ty> = inst[start..].iter().map(|ty| self.settled(*ty)).collect();
        // The method's own bindings are checked over its own parameters, which is
        // where a `where I: IntoIterator<Item = …>` on the method lands.
        let own_broken = self.res.broken_assoc_bounds(self.store, &method.own_params, &settled);
        if let Some((arg, trait_def, name, want, found)) = own_broken.into_iter().next() {
            self.res.reported_assoc = Some((arg, trait_def, name.clone()));
            let trait_name = self.res.trait_name(self.store, trait_def);
            let arg_name = self.shown(arg);
            let want_name = self.res.ty_name(want);
            let message = match found {
                Some(found) => {
                    let found_name = self.res.ty_name(found);
                    format!("the trait bound `{arg_name}: {trait_name}` is not satisfied: the associated type `{name}` is `{found_name}`, not `{want_name}`")
                }
                None => format!("the trait bound `{arg_name}: {trait_name}` is not satisfied: nothing here binds the associated type `{name}`, and the bound asks for `{want_name}`"),
            };
            self.diags.error(Code::ASSOC_TYPE_MISMATCH, span, message);
            return Err(());
        }
        if self.res.bounds_hold(&method.own_params, &settled) {
            return Ok(());
        }
        for (param, arg) in method.own_params.iter().zip(settled.iter()) {
            for bound in &param.bounds {
                if !self.res.bounds_hold(std::slice::from_ref(param), &[*arg]) {
                    let trait_name = self.res.trait_name(self.store, *bound);
                    self.diags.error(
                        Code::TRAIT_NOT_IMPLEMENTED,
                        span,
                        format!("the trait bound `{}: {trait_name}` is not satisfied", self.shown(*arg)),
                    );
                    return Err(());
                }
            }
        }
        Ok(())
    }

    /// A signature with its impl parameters substituted: the shape a call's
    /// arguments are checked against.
    fn shape_of_sig(&mut self, sig: &FnSig, inst: &[Ty]) -> FnSig {
        // The arguments are settled first: an impl parameter bound during the
        // lookup is a `GenVar` that already stands for a concrete type, and a shape
        // built from the variable rather than from the type is a different
        // instantiation from the one the callee's own body was checked at.
        let inst: Vec<Ty> = inst.iter().map(|ty| self.settled(*ty)).collect();
        let inst = inst.as_slice();
        let mut params = Vec::with_capacity(sig.params.len());
        for param in &sig.params {
            params.push(self.res.subst_shape(&mut *self.store, *param, inst));
        }
        let ret = self.res.subst_shape(&mut *self.store, sig.ret, inst);
        FnSig { params, ret }
    }

    /// A struct literal or an enum-variant constructor's arguments, positionally
    /// against the variant's fields. `inst` is the instantiation the type is being
    /// built at, open generics included.
    fn check_variant_ctor(
        &mut self,
        def: DefId,
        mut inst: Vec<Ty>,
        variant: u32,
        args: &[ExprTree],
        hint: Option<Ty>,
        span: Span,
    ) -> Result<TExpr, ()> {
        // A construction with nothing to infer from starts one open generic per
        // parameter: `Pair { a: 1, b: 2 }` settles them on the fields.
        let expected = self.res.params(def).len();
        if expected == 0 {
            inst.clear();
        } else if inst.len() != expected {
            inst = (0..expected).map(|_| self.fresh_generic(span)).collect();
        }
        // An expected type of this same constructor seeds the instantiation:
        // `Result::Err(x)` where a `Result<i64, Box<dyn Error>>` is wanted checks `x`
        // against `Box<dyn Error>` rather than against an open variable that settles
        // on `x`'s own type and refuses the coercion the position asked for. It is
        // rustc's expected-type propagation for a constructor, and it is the only
        // place a coercion into an instantiation can happen at all.
        if let Some(hint) = hint {
            let hint = self.representative(hint);
            if let Some((hint_def, hint_args)) = self.decompose(hint) {
                if hint_def == def && hint_args.len() == expected {
                    inst = hint_args;
                }
            }
        }
        let Some(field_tys) = self.variant_field_tys(def, &inst, variant) else {
            refusal(self.diags, span, "constructing this type");
            return Err(());
        };
        let callable = self
            .res
            .adt(def)
            .and_then(|adt| adt.variants.get(variant as usize))
            .is_some_and(|variant| variant.tuple);
        // A constructor writes every field, so a type with one field this module
        // may not write has a private constructor: rustc's E0603, which it reports
        // for the constructor rather than the field.
        let hidden = self
            .res
            .adt(def)
            .and_then(|adt| adt.variants.get(variant as usize))
            .map(|declared| {
                declared
                    .fields
                    .iter()
                    .enumerate()
                    .find(|(index, _)| !self.field_readable(def, *index as u32))
                    .map(|_| declared)
            })
            .flatten();
        if let Some(declared) = hidden {
            // rustc names the constructor by the type for a struct and by the
            // variant for an enum, and both are "private" under E0603.
            let message = match self.res.adt(def).map(|adt| adt.kind) {
                Some(AdtKind::Enum) => format!("variant constructor `{}` is private", declared.name),
                _ => format!(
                    "tuple struct constructor `{}` is private",
                    self.res.adt_name(def).unwrap_or("this type")
                ),
            };
            self.diags.error(Code::PRIVATE_ITEM, span, message);
            return Err(());
        }
        if field_tys.is_empty() && !callable {
            // A unit variant is a value, not a function: `E::A()` has nothing to
            // call, which is rustc's E0618. `E::A()` declared with parentheses is
            // a constructor of zero fields and stays callable.
            self.diags.error(
                Code::NOT_CALLABLE,
                span,
                format!(
                    "expected function, found enum variant `{}::{}`",
                    self.res.adt_name(def).unwrap_or("enum"),
                    self.variant_name(def, variant).unwrap_or_default()
                ),
            );
            return Err(());
        }
        if args.len() != field_tys.len() {
            self.diags.error(
                Code::WRONG_ARG_COUNT,
                span,
                format!(
                    "this function takes {} argument{} but {} {} supplied",
                    field_tys.len(),
                    if field_tys.len() == 1 { "" } else { "s" },
                    args.len(),
                    if args.len() == 1 { "was" } else { "were" }
                ),
            );
            return Err(());
        }
        let mut fields = Vec::with_capacity(args.len());
        for (arg, ty) in args.iter().zip(field_tys) {
            fields.push(self.check_expr(arg, Some(ty))?);
        }
        Ok(TExpr {
            ty: self.res.app(def, inst.clone()),
            span,
            kind: TExprKind::Struct { def, inst, variant: Some(variant), fields },
        })
    }

    /// `String::new()` and `String::from(&str)`.
    ///
    /// `String` is a type of the language here rather than a declared struct, so
    /// its constructors are read at the call. `from` is the `&str` conversion
    /// rustc's `From<&str> for String` performs, and a `&String` reaches it by
    /// reading as the view. Every other source is `E0277` — the trait bound rustc
    /// names — including a `String`, which rustc's identity `impl<T> From<T> for T`
    /// accepts and this build does not.
    fn check_string_ctor(&mut self, name: &str, args: &[ExprTree], span: Span) -> Result<TExpr, ()> {
        match (name, args.len()) {
            ("new", 0) => Ok(TExpr { ty: Ty::String, span, kind: TExprKind::StringNew }),
            ("from", 1) => {
                let source = self.check_expr(&args[0], None)?;
                match self.representative(source.ty) {
                    Ty::Str => Ok(TExpr { ty: Ty::String, span, kind: TExprKind::StringFrom(Box::new(source)) }),
                    // rustc answers `From<i64> for String` with `E0277`, the
                    // trait bound it is missing; this build has the one impl and
                    // says the same thing with the same code.
                    other => {
                        self.diags.error(
                            Code::TRAIT_NOT_IMPLEMENTED,
                            span,
                            format!(
                                "the trait bound `String: From<{}>` is not satisfied",
                                self.shown(other)
                            ),
                        );
                        Err(())
                    }
                }
            }
            ("new", count) => {
                self.diags.error(
                    Code::WRONG_ARG_COUNT,
                    span,
                    format!("this function takes 0 arguments but {count} were supplied"),
                );
                Err(())
            }
            ("from", count) => {
                self.diags.error(
                    Code::WRONG_ARG_COUNT,
                    span,
                    format!("this function takes 1 argument but {count} were supplied"),
                );
                Err(())
            }
            _ => unreachable!("only `new` and `from` reach here"),
        }
    }

    /// `Ok(value)` / `Err(error)`, the two constructors a crate's prelude brings
    /// into scope.
    ///
    /// rustc's prelude re-exports them from `std::result::Result`, so an
    /// unqualified `Ok` is that enum's variant wherever the expected type does not
    /// say otherwise. It does say otherwise inside a `fmt` method, whose return
    /// type is this build's nominal `core::fmt::Result` — a different enum with
    /// variants of the same names — so the expected type is consulted first and
    /// the prelude's `Result` is the fallback.
    fn check_result_variant(
        &mut self,
        name: &str,
        args: &[ExprTree],
        expected: Option<Ty>,
        span: Span,
    ) -> Result<TExpr, ()> {
        if let Some(want) = expected.map(|ty| self.representative(ty)) {
            if let Ty::Adt(def) = want {
                if let Some(variant) = self.variant_of(def, name) {
                    let made = self.check_variant_ctor(def, Vec::new(), variant, args, Some(want), span)?;
                    let ty = self.expect(span, made.ty, expected)?;
                    return Ok(TExpr { ty, ..made });
                }
            }
        }
        let path: Vec<String> = ["std", "result", "Result"].iter().map(|name| (*name).to_owned()).collect();
        let Some(def) = self.try_type_path(&path, span) else {
            self.diags.error(Code::NAME_NOT_FOUND, span, format!("cannot find function `{name}` in this scope"));
            return Err(());
        };
        let Some(variant) = self.variant_of(def, name) else { unreachable!("`Result` declares both") };
        let made = self.check_variant_ctor(def, Vec::new(), variant, args, expected, span)?;
        let ty = self.expect(span, made.ty, expected)?;
        Ok(TExpr { ty, ..made })
    }

    fn variant_name(&self, def: DefId, variant: u32) -> Option<String> {
        self.res.adt(def)?.variants.get(variant as usize).map(|v| v.name.clone())
    }

    fn variant_field_tys(&mut self, def: DefId, inst: &[Ty], variant: u32) -> Option<Vec<Ty>> {
        let fields: Vec<Ty> = self.res.adt(def)?.variants.get(variant as usize)?.fields.iter().map(|f| f.ty).collect();
        Some(fields.into_iter().map(|ty| self.res.subst_shape(&mut *self.store, ty, inst)).collect())
    }

    /// A formatting argument is *read*, never moved: `println!("{}", p)` borrows
    /// `p` for the duration of the call, so a type that is not `Copy` can be
    /// formatted twice. A bare local is read without a move; everything else is
    /// checked as an ordinary expression.
    fn check_format_arg(&mut self, expr: &ExprTree) -> Result<TExpr, ()> {
        if let ExprKind::Path(payload) = &expr.kind {
            let segments = &payload.segments;
            if segments.len() == 1 {
                if let Some(local) = self.lookup_local(&segments[0]) {
                    // The argument is borrowed, not moved — but a binding that gave
                    // its value away holds nothing to borrow, and rustc says so with
                    // `E0382` before the macro expands.
                    self.read_initialized(local, expr.span)?;
                    let decl = &self.locals[local as usize];
                    if decl.moved {
                        let name = decl.name.clone();
                        self.diags.error(Code::USE_OF_MOVED, expr.span, format!("use of moved value: `{name}`"));
                        return Err(());
                    }
                    return Ok(TExpr {
                        ty: self.locals[local as usize].ty,
                        span: expr.span,
                        kind: TExprKind::Local(local),
                    });
                }
            }
        }
        self.check_expr(expr, None)
    }

    /// A method call: resolve through the receiver's type, check the receiver
    /// against the method's own receiver (borrowing it when the method asks for a
    /// reference), then the arguments.
    fn check_method_call(
        &mut self,
        receiver: &ExprTree,
        name: &str,
        name_span: Span,
        type_args: &[TySrc],
        args: &[ExprTree],
        span: Span,
        expected: Option<Ty>,
    ) -> Result<TExpr, ()> {
        // An iterator chain written at this expression is checked from the syntax
        // down, so its closures run where the chain says rather than where they
        // were written. A receiver that is not a chain rooted at a sequence is left
        // to the surface below, which is what a user's own `map` reaches.
        if let Some(call) = self.iter_chain_call(receiver, name, args, span, expected)? {
            return Ok(call);
        }
        // `len()` on an array or a slice is built in: the length is the array's
        // type or the slice's fat pointer, and no trait here declares it. A place
        // is read without moving it, and anything else — `(&a[1..])` — is a value
        // the length is taken of, so the method is never "missing" on a type that
        // has one.
        if matches!(name, "len" | "is_empty") && args.is_empty() {
            let receiver_expr = match self.is_place(receiver) {
                true => {
                    let (place, ty) = self.read_through_reference(receiver)?;
                    TExpr { ty, span: receiver.span, kind: TExprKind::Read { place } }
                }
                false => self.check_expr(receiver, None)?,
            };
            if let Some(call) = self.sequence_len_call(receiver_expr, name, span) {
                return Ok(call);
            }
        }
        // `as_ptr`/`as_mut_ptr` on an array or a slice, and `ptr.cast::<T>()`:
        // the address of the first element, and a pointer renamed. No trait
        // declares them, so they are read here like `len` — an array's address
        // is its place's, a slice's is its data word.
        if matches!(name, "as_ptr" | "as_mut_ptr") && args.is_empty() && type_args.is_empty() {
            if let Some(call) = self.as_ptr_call(receiver, name == "as_mut_ptr", span, expected)? {
                return Ok(call);
            }
        }
        if name == "cast" && args.is_empty() && type_args.len() == 1 {
            if let Some(call) = self.raw_ptr_cast_call(receiver, &type_args[0], span, expected)? {
                return Ok(call);
            }
        }
        // `ptr.add(n)` / `ptr.offset(n)` / `ptr.wrapping_add(n)`: inherent raw
        // pointer arithmetic, no trait declares it. `add` takes a `usize`,
        // `offset` an `isize`; both answer the pointer `n` elements on.
        if matches!(name, "add" | "offset" | "wrapping_add" | "wrapping_offset" | "sub" | "wrapping_sub") && args.len() == 1 && type_args.is_empty() {
            if let Some(call) = self.raw_ptr_offset_call(receiver, name, &args[0], span, expected)? {
                return Ok(call);
            }
        }
        // `slice.try_into()` and the `try_into().unwrap()` chain: the array
        // length is read off the type the position wants, which no signature
        // here declares — `Unsigned::fmt`'s `&mut Self::Buffer` parameter is
        // the shape that needs it.
        if name == "try_into" && args.is_empty() {
            if let Some(call) = self.slice_try_into(receiver, span, expected)? {
                return Ok(call);
            }
        }
        // `x.into()` / `x.as_ref()`: the blanket conversions. Their target is
        // the type this position wants, so they are read here, before the
        // receiver is taken apart for an ordinary lookup — a generic bound
        // (`T: Into<U>`, `T: AsRef<str>`) settles to these at the instantiation
        // that chooses `T` and `U`.
        if name == "into" && args.is_empty() {
            if let Some(call) = self.into_call(receiver, span, expected)? {
                return Ok(call);
            }
        }
        if name == "as_ref" && args.is_empty() {
            if let Some(call) = self.as_ref_call(receiver, span, expected)? {
                return Ok(call);
            }
        }
        if name == "to_string" && args.is_empty() {
            if let Some(call) = self.to_string_call(receiver, span)? {
                return Ok(call);
            }
        }
        if matches!(name, "char_indices" | "chars") && args.is_empty() {
            if let Some(call) = self.str_iter_call(receiver, name, span)? {
                return Ok(call);
            }
        }
        if name == "unwrap" && args.is_empty() {
            if let Some(call) = self.slice_try_into_unwrap(receiver, span, expected)? {
                return Ok(call);
            }
            if let Some(call) = self.int_try_into_unwrap_expect(receiver, span, expected, None, false)? {
                return Ok(call);
            }
        }
        // An integer `try_into` after the slice one above: the target width is
        // the `Result` payload the position wants.
        if name == "try_into" && args.is_empty() {
            if let Some(call) = self.int_try_into(receiver, span, expected)? {
                return Ok(call);
            }
        }
        // `int.try_into().unwrap_or(default)`: the miss answers the default
        // instead of panicking.
        if name == "unwrap_or" && args.len() == 1 {
            if let ExprKind::MethodCall(inner) = &receiver.kind {
                if inner.name == "try_into" && inner.args.is_empty() {
                    if let Some((source, source_ty)) = self.int_receiver(&inner.receiver, span)? {
                        let target_ty = match expected.map(|ty| self.representative(ty)) {
                            Some(Ty::Int(int)) => Some(int),
                            _ => None,
                        };
                        let Some(target_ty) = target_ty else {
                            refusal(
                                self.diags,
                                span,
                                "a `try_into().unwrap_or(..)` on an integer whose target type this build cannot read from the expected type",
                            );
                            return Err(());
                        };
                        let target = Ty::Int(target_ty);
                        let fits = self.int_fits(source.clone(), source_ty, target_ty, span);
                        let converted = TExpr {
                            ty: target,
                            span,
                            kind: TExprKind::Cast { value: Box::new(source), to: target },
                        };
                        let default = self.check_expr(&args[0], Some(target))?;
                        return Ok(TExpr {
                            ty: target,
                            span,
                            kind: TExprKind::If {
                                cond: Box::new(fits),
                                then: TBlock { stmts: Vec::new(), tail: Some(Box::new(converted)), ty: target, diverges: false },
                                otherwise: Some(Box::new(default)),
                            },
                        });
                    }
                }
            }
        }
        // `int.try_into().expect(msg)`: the message is the literal the chain
        // carries, and a non-literal one names a shape this build refuses
        // rather than guesses at.
        if name == "expect" && args.len() == 1 {
            if let ExprKind::MethodCall(inner) = &receiver.kind {
                if inner.name == "try_into" && inner.args.is_empty() {
                    let message = match &args[0].kind {
                        ExprKind::Str(text) => Some(text.clone()),
                        _ => None,
                    };
                    if let Some(call) = self.int_try_into_unwrap_expect(receiver, span, expected, message, true)? {
                        return Ok(call);
                    }
                }
            }
        }
        // The receiver is read *without* moving it: whether `p.area()` moves `p`
        // depends on the method's receiver (`&self` borrows, `self` moves), and
        // the method is not chosen yet. A receiver that is a bare local keeps its
        // identity so the move can be recorded once the receiver kind is known.
        let (mut receiver_expr, mut receiver_local) = match &receiver.kind {
            ExprKind::Path(payload) if payload.segments.len() == 1 => match self.lookup_local(&payload.segments[0]) {
                Some(local) => (
                    TExpr { ty: self.locals[local as usize].ty, span: receiver.span, kind: TExprKind::Local(local) },
                    Some(local),
                ),
                None => (self.check_expr(receiver, None)?, None),
            },
            _ => match self.is_place(receiver) {
                true => {
                    let (place, ty) = self.check_place(receiver)?;
                    (TExpr { ty, span: receiver.span, kind: TExprKind::Read { place } }, None)
                }
                false => (self.check_expr(receiver, None)?, None),
            },
        };
        // A receiver that is a reference to a container reads through it: `out.push(v)`
        // on `out: &mut Vec<T>` is `(*out).push(v)`, and every surface below — the
        // builtin container methods, the lookup, the iterator adapters — then sees
        // the pointee's own place rather than a shape it would have to treat apart.
        if let Ty::RefTo { pointee, .. } = self.representative(receiver_expr.ty) {
            if let Some(pointee) = self.store.pointee_of(pointee) {
                let place = match &receiver_expr.kind {
                    TExprKind::Local(local) => Some(TPlace { local: *local, projections: vec![TProjection::Deref] }),
                    TExprKind::Read { place } => {
                        let mut place = place.clone();
                        place.projections.push(TProjection::Deref);
                        Some(place)
                    }
                    _ => None,
                };
                if let Some(place) = place {
                    receiver_expr = TExpr { ty: pointee, span: receiver_expr.span, kind: TExprKind::Read { place } };
                    receiver_local = None;
                }
            }
        }
        // `iter`/`into_iter` over a sequence value, and the adapters and consumers
        // over a value this build's iterator is: a vector, or a chain bound to a
        // name. A receiver that is none of those is left to the surface below.
        if let Some(call) = self.iter_value_call(receiver_expr.clone(), name, args, span, expected)? {
            return Ok(call);
        }
        // A receiver whose own `impl Deref` binds `Target = str` reads through its
        // `deref` call first: `n.len()` is `n.deref().len()`, and the string and
        // slice methods are then the ordinary ones. The target comes from the
        // resolved row, so a type this compiler has never heard of gets the same
        // treatment as `String`.
        if let Ty::Adt(def) = self.representative(receiver_expr.ty) {
            let derefs_to_text = name != "deref"
                && name != "deref_mut"
                && self.res.deref_impl(Ty::Adt(def), false).is_some_and(|row| row.target == Ty::Str);
            if derefs_to_text {
                if let Some((call, target)) = self.deref_call(receiver_expr.clone(), Ty::Adt(def), span, false) {
                    if target == Ty::Str || self.representative(call.ty) == Ty::Str {
                        receiver_expr = call;
                        receiver_local = None;
                    }
                }
            }
        }
        let mut receiver_ty = self.representative(receiver_expr.ty);
        // The receiver's own type is what the method is looked up on: a reference
        // receiver is the pointee's type, an applied type its template.
        let base_ty = match receiver_ty {
            Ty::Ref { def, .. } => Ty::Adt(def),
            Ty::AppRef { app, .. } => Ty::App(app),
            // `&u8` is looked up as `u8`: `LEAF.get_unchecked(i).wrapping_shr(n)`
            // calls an integer's own method through the reference `get` handed
            // back, which is what rustc's autoderef does.
            Ty::PrimRef { elem, .. } => elem.ty(),
            other => other,
        };
        // `get` and `get_unchecked` on an array, a slice or a vector: the address
        // of an element, without the panic a plain index makes. `get` reports an
        // absent element as an empty option; `get_unchecked` is the caller's
        // promise that the index is in bounds, and it is an `unsafe` operation
        // for exactly that reason.
        if matches!(name, "get" | "get_unchecked" | "get_mut" | "get_unchecked_mut")
            && args.len() == 1
            && matches!(base_ty, Ty::Slice { .. } | Ty::Array { .. } | Ty::Vec { .. })
        {
            let checked = matches!(name, "get" | "get_mut");
            let mutable = matches!(name, "get_mut" | "get_unchecked_mut");
            if !checked {
                self.require_unsafe(span, &format!("a call to `{name}`"))?;
            }
            // `get_unchecked(offset..)`: a range argument is the subslice
            // itself, unchecked as the name promises (this build's slice
            // ranges still check their bounds, which only an out-of-range
            // program — UB under rustc — could observe). The checked range
            // forms answer an `Option` this build does not build here.
            if let ExprKind::Range { .. } = &args[0].kind {
                if checked {
                    refusal(
                        self.diags,
                        span,
                        &format!("a `{name}` with a range argument (an `Option` slice this build does not build)"),
                    );
                    return Err(());
                }
                let subslice = self.check_slice_range(receiver, &args[0], mutable, span)?;
                let ty = self.expect(span, subslice.ty, expected)?;
                return Ok(TExpr { ty, ..subslice });
            }
            let (place, elem) = self.check_index_base(receiver, span)?;
            let usize_ty = Ty::Int(IntTy::Usize);
            let index = self.check_expr(&args[0], Some(usize_ty))?;
            let index = self.coerce(span, usize_ty, index)?;
            let ty = match checked {
                true => Ty::OptRef { elem, mutable },
                false => Ty::PrimRef { elem, mutable },
            };
            return Ok(TExpr {
                ty,
                span,
                kind: TExprKind::SliceGet { base: place, index: Box::new(index), elem, checked },
            });
        }
        // `clone` on a `String` is a copy of its bytes: there is no `&self`
        // receiver on `String` for an impl to spell, so the call is the view
        // and the copy the checker already builds for `&str::to_string`.
        if name == "clone" && args.is_empty() && base_ty == Ty::String {
            let text = self.check_method_call(receiver, "as_str", name_span, &[], &[], span, Some(Ty::Str))?;
            return Ok(TExpr { ty: Ty::String, span, kind: TExprKind::StrToString(Box::new(text)) });
        }
        // `hash` on a `String` mixes its bytes: the same missing `&self`
        // receiver, answered by the `Hasher`'s own `write_str` on the view.
        if name == "hash" && args.len() == 1 && base_ty == Ty::String {
            let text = self.check_method_call(receiver, "as_str", name_span, &[], &[], span, Some(Ty::Str))?;
            let state = self.check_expr(&args[0], None)?;
            let state_base = match self.representative(state.ty) {
                Ty::Ref { def, .. } => Ty::Adt(def),
                Ty::AppRef { app, .. } => Ty::App(app),
                Ty::PrimRef { elem, .. } => elem.ty(),
                other => other,
            };
            if let Lookup::Found(method, inst) = self.applicable_method(state_base, "write_str", span, true) {
                let sig = self.shape_of_sig(&method.sig, &inst);
                let checked = self.coerce(span, sig.params.first().copied().unwrap_or(Ty::Str), text)?;
                return Ok(TExpr {
                    ty: sig.ret,
                    span,
                    kind: TExprKind::MethodCall { callee: method.def, inst, receiver: Box::new(state), autoref: Some(true), args: vec![checked] },
                });
            }
        }
        // `clone` on a value this build copies by reading it is the value
        // itself — the scalar/array/tuple leaves whose `Clone` is `Copy`'s
        // read. A named type's clone is its impl's (looked up below), and a
        // container's is its element walk, so both are left to that lookup.
        if name == "clone"
            && args.is_empty()
            && !matches!(base_ty, Ty::Adt(_) | Ty::App(_) | Ty::AppRef { .. } | Ty::Vec { .. } | Ty::String | Ty::Option { .. } | Ty::Box(_) | Ty::ArrayParam { .. })
            && self.copies_by_read(base_ty)
        {
            if self.representative(receiver_expr.ty) == base_ty {
                return Ok(TExpr { ty: base_ty, span, kind: receiver_expr.kind });
            }
            let place = match &receiver_expr.kind {
                TExprKind::Local(local) => Some(TPlace { local: *local, projections: vec![TProjection::Deref] }),
                TExprKind::Read { place } => {
                    let mut place = place.clone();
                    place.projections.push(TProjection::Deref);
                    Some(place)
                }
                _ => None,
            };
            if let Some(place) = place {
                return Ok(TExpr { ty: base_ty, span, kind: TExprKind::Read { place } });
            }
        }
        // `clone` on a tuple is rustc's builtin `Clone`: element by element, which
        // for a tuple whose elements are all `Copy` is the value itself. A tuple
        // that holds something owning is refused by name, because an element's own
        // `clone` is what this would have to call and this build has no tuple
        // `Clone` impl to call it from.
        if name == "clone" && args.is_empty() && matches!(base_ty, Ty::Tuple(_)) {
            let Ty::Tuple(index) = base_ty else { unreachable!("guarded above") };
            let members = self.store.tuple_of(index).map(|row| row.to_vec()).unwrap_or_default();
            if members.iter().all(|member| self.copies_by_read(*member)) {
                return Ok(receiver_expr);
            }
            refusal(
                self.diags,
                span,
                &format!(
                    "a `clone` of a tuple whose elements own something (`{}`)",
                    self.ty_text(base_ty)
                ),
            );
            return Err(());
        }
        // A vector's and an option's own methods are built in, beside `len()` on
        // an array and a slice: `Vec` is a built-in type here, so no impl declares
        // them and no trait provides them.
        match base_ty {
            Ty::Vec { elem } => {
                // `a.chain(b)`: `a`'s elements, then `b`'s. rustc's is an adapter
                // over two iterators; here both sides are vectors and the answer is
                // a third, so the method consumes both — and a temporary needs no
                // place, which is what lets `x.into_iter().chain(y)` read.
                if name == "chain" && args.len() == 1 {
                    let other = self.check_expr(&args[0], None)?;
                    // rustc's `chain` takes any `IntoIterator`, and the one this
                    // build's callers pass beside a vector is an `Option` — whose
                    // materialised answer is the vector of nought or one it becomes.
                    let second = match self.representative(other.ty) {
                        Ty::Option { elem: held } if held == elem => TExpr {
                            ty: Ty::Vec { elem },
                            span: other.span,
                            kind: TExprKind::OptionIntoIter { option: Box::new(other) },
                        },
                        _ => self.coerce(span, receiver_expr.ty, other)?,
                    };
                    if self.representative(second.ty) != self.representative(receiver_expr.ty) {
                        self.diags.error(
                            Code::TYPE_MISMATCH,
                            span,
                            format!(
                                "mismatched types: expected `{}`, found `{}`",
                                self.shown(receiver_expr.ty),
                                self.shown(second.ty)
                            ),
                        );
                        return Err(());
                    }
                    return Ok(TExpr {
                        ty: receiver_expr.ty,
                        span,
                        kind: TExprKind::VecChain { first: Box::new(receiver_expr), second: Box::new(second) },
                    });
                }
                // A captured vector lives in the closure's environment, not in a
                // frame slot of its own body: the same walk the path form takes.
                let env_local = self.closure.as_ref().map(|closure| closure.env_local);
                let (place, captured) = match &receiver_expr.kind {
                    TExprKind::Local(local) => match self.capture_of(*local) {
                        Some(access) => (self.capture_place(access), true),
                        None => (TPlace { local: *local, projections: Vec::new() }, false),
                    },
                    // A capture read on the way in is already the environment
                    // field, which `check_place` built: the closure's own frame slot
                    // is not where the vector is.
                    TExprKind::Read { place } => (place.clone(), Some(place.local) == env_local),
                    _ => {
                        refusal(self.diags, span, &format!("`{name}` on a `Vec` that is not a place"));
                        return Err(());
                    }
                };
                // Every one of these reads the vector's three words through the
                // place, whether it writes them or not: none of them moves it.
                let through = |place: &TPlace, ty: Ty| TExpr { ty, span: receiver_expr.span, kind: TExprKind::Read { place: place.clone() } };
                let arity = match name {
                    "push" => 1,
                    "len" | "capacity" | "pop" | "clear" => 0,
                    _ => usize::MAX,
                };
                if arity != usize::MAX && arity != args.len() {
                    let arguments = match arity {
                        1 => "1 argument",
                        _ => "0 arguments",
                    };
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this method takes {arguments} but {} were supplied", args.len()),
                    );
                    return Err(());
                }
                // A closure's environment holds the vector's three words — copied
                // for a by-value capture, pointed at for a by-reference one — and a
                // method that grows it would write one of the two and leave the
                // other stale. Reading the words through the environment is fine;
                // changing them is refused by name rather than emitted wrongly.
                let mut writer = |checker: &mut Self| -> Result<(), ()> {
                    if captured {
                        refusal(
                            checker.diags,
                            span,
                            &format!(
                                "`{name}` on a vector reached through a closure's environment (this build reads the environment's copy of the vector's words but cannot write them back)"
                            ),
                        );
                        return Err(());
                    }
                    checker.check_place_can_write(&place, span, false)
                };
                match name {
                    "len" => {
                        let value = through(&place, receiver_expr.ty);
                        return Ok(TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Len(Box::new(value)) });
                    }
                    // A method `std`'s vector has and this build does not is a
                    // surface it has not implemented, which is `BUSTY002` — a
                    // refusal a build system reads as "not built yet" — rather than
                    // `E0599`, which would tell the reader no such method exists.
                    "extend" => {
                        if args.len() != 1 {
                            self.diags.error(Code::WRONG_ARG_COUNT, span, format!("this method takes 1 argument but {} were supplied", args.len()));
                            return Err(());
                        }
                        writer(self)?;
                        let other = self.check_expr_temp_ok(&args[0], Some(Ty::Vec { elem }))?;
                        return Ok(TExpr { ty: Ty::Unit, span, kind: TExprKind::VecExtend { base: place, other: Box::new(other) } });
                    }
                    "sort" => {
                        if !args.is_empty() {
                            self.diags.error(Code::WRONG_ARG_COUNT, span, format!("this method takes 0 arguments but {} were supplied", args.len()));
                            return Err(());
                        }
                        match elem {
                            ElemTy::Int(_) | ElemTy::Bool | ElemTy::Char => {}
                            _ => {
                                refusal(self.diags, span, &format!("`sort` on a `Vec` of `{}` (this build orders integers, `bool` and `char`; `f32`/`f64` have no `Ord` in rustc either)", self.shown(elem.ty())));
                                return Err(());
                            }
                        }
                        writer(self)?;
                        return Ok(TExpr { ty: Ty::Unit, span, kind: TExprKind::VecSort { base: place, elem } });
                    }
                    name if UNIMPLEMENTED_VEC_METHODS.contains(&name) => {
                        refusal(self.diags, span, &format!("a `Vec` method this build does not implement (`{name}`)"));
                        return Err(());
                    }
                    "capacity" => {
                        let value = through(&place, receiver_expr.ty);
                        return Ok(TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Capacity(Box::new(value)) });
                    }
                    "push" => {
                        writer(self)?;
                        let value = self.check_expr(&args[0], Some(elem.ty()))?;
                        let value = self.coerce(span, elem.ty(), value)?;
                        return Ok(TExpr { ty: Ty::Unit, span, kind: TExprKind::VecPush { base: place, value: Box::new(value) } });
                    }
                    "pop" => {
                        writer(self)?;
                        let value = through(&place, receiver_expr.ty);
                        return Ok(TExpr { ty: Ty::Option { elem }, span, kind: TExprKind::VecPop(Box::new(value)) });
                    }
                    "clear" => {
                        writer(self)?;
                        return Ok(TExpr { ty: Ty::Unit, span, kind: TExprKind::VecClear(place) });
                    }
                    _ => {}
                }
            }
            // A `Path`/`PathBuf`/`OsStr`/`OsString` method this build does not have,
            // named as such rather than as a missing method.
            _ if UNIMPLEMENTED_TEXT_METHODS.contains(&name) && self.is_text_ty(base_ty) => {
                refusal(self.diags, span, &format!("a `std::path`/`std::ffi` method this build does not implement (`{name}`)"));
                return Err(());
            }
            // A `Command` method this build does not have, named as such.
            _ if UNIMPLEMENTED_COMMAND_METHODS.contains(&name)
                && self
                    .store
                    .prelude
                    .is_some_and(|prelude| matches!(self.res.decompose(base_ty), Some((template, _)) if template == prelude.command)) =>
            {
                refusal(self.diags, span, &format!("a `Command` method this build does not implement (`{name}`)"));
                return Err(());
            }
            // `Result::ok`, which is the one `Result` method whose answer is an
            // `Option` of the payload. It cannot be declared in the prelude's
            // source: `Option<T>` with `T` a parameter has no payload type here,
            // and a body generic in `T` would be checked with one.
            _ if name == "ok" && args.is_empty() => {
                let Some(prelude) = self.store.prelude else { return Err(()) };
                let Some((template, params)) = self.res.decompose(base_ty) else { return Err(()) };
                if template == prelude.result && params.len() == 2 {
                    let Some(elem) = ElemTy::of(params[0]) else {
                        refusal(self.diags, span, "`ok` on a `Result` whose payload has no `Option` here");
                        return Err(());
                    };
                    return Ok(TExpr {
                        ty: Ty::Option { elem },
                        span,
                        kind: TExprKind::Ok { value: Box::new(receiver_expr) },
                    });
                }
            }
            // `Result::map` / `map_err`: the payload-transforming halves of the
            // `Result` surface, the same shape `Option::map` takes below. The
            // function is checked against the signature rustc's bound gives it.
            _ if (name == "map" || name == "map_err" || name == "and_then" || name == "unwrap_or_else")
                && args.len() == 1
                && self.store.prelude.is_some_and(|prelude| {
                    self.res.decompose(base_ty).is_some_and(|(template, params)| template == prelude.result && params.len() == 2)
                }) =>
            {
                let Some(prelude) = self.store.prelude else { return Err(()) };
                let Some((template, params)) = self.res.decompose(base_ty) else { return Err(()) };
                if template == prelude.result && params.len() == 2 {
                    let (ok_ty, err_ty) = (params[0], params[1]);
                    let seen = match name {
                        "map" | "and_then" => ok_ty,
                        _ => err_ty,
                    };
                    // The hint's return is a fresh generic, not `seen`: `map_err`'s
                    // whole point is answering a different error type
                    // (`|e| e.len()` answers `usize` from a `&str`), and
                    // hinting `seen` refuses exactly that.
                    let fresh = self.fresh_generic(span);
                    let hint = FnSig { params: vec![seen], ret: fresh };
                    let f = match &args[0].kind {
                        ExprKind::Closure(payload) => {
                            let ClosureExpr { params, body, by_move, ret } = &**payload;
                            self.check_closure(args[0].span, params, body, *by_move, ret, Some(&hint))?
                        }
                        _ => self.check_expr(&args[0], None)?,
                    };
                    let Some(sig) = self.callable_sig(f.ty) else {
                        self.diags.error(Code::NOT_CALLABLE, span, format!("expected a closure, found `{}`", self.shown(f.ty)));
                        return Err(());
                    };
                    if sig.params.len() != 1 {
                        self.diags.error(
                            Code::CLOSURE_WRONG_ARG_COUNT,
                            span,
                            format!("this function takes {} argument{} but 0 were supplied", sig.params.len(), if sig.params.len() == 1 { "" } else { "s" }),
                        );
                        return Err(());
                    }
                    if !self.expr_diverges(&f) {
                        self.expect(span, seen, Some(sig.params[0]))?;
                    }
                    let _ = self.expect(span, sig.ret, None)?;
                    let body_answer = self.representative(sig.ret);
                    let out_ty = match self.representative(fresh) {
                        open @ (Ty::GenVar(_) | Ty::IntVar(_) | Ty::FloatVar(_)) if !matches!(body_answer, Ty::GenVar(_) | Ty::IntVar(_) | Ty::FloatVar(_)) => {
                            let _ = self.unify(fresh, body_answer);
                            body_answer
                        }
                        _ => self.representative(fresh),
                    };
                    let result_def = template;
                    let out_params = match name {
                        "map" => vec![out_ty, err_ty],
                        "and_then" => {
                            let (_, parts) = self.res.decompose(out_ty).ok_or(())?;
                            if parts.len() != 2 {
                                refusal(self.diags, span, &format!("`and_then` on a `Result` whose function answers `{}` (not a `Result`)", self.shown(out_ty)));
                                return Err(());
                            }
                            // The closure's `Ok(..)` tail names no error type:
                            // `and_then` carries the receiver's, which is
                            // rustc's inference for the open half.
                            parts.iter().map(|part| match self.representative(*part) {
                                open @ (Ty::GenVar(_) | Ty::IntVar(_) | Ty::FloatVar(_)) => {
                                    let carried = if *part == parts[0] { ok_ty } else { err_ty };
                                    let _ = self.unify(open, carried);
                                    carried
                                }
                                other => other,
                            }).collect()
                        }
                        "unwrap_or_else" => vec![out_ty, err_ty],
                        _ => vec![ok_ty, out_ty],
                    };
                    let Some(out_def) = self.res.instantiate(&mut *self.store, result_def, &out_params) else {
                        refusal(self.diags, span, "`map` on a `Result` whose instantiation this build cannot settle");
                        return Err(());
                    };
                    let receiver_box = Box::new(receiver_expr);
                    let f_box = Box::new(f);
                    let kind = match name {
                        "map" => TExprKind::ResultMap { value: receiver_box, f: f_box },
                        "map_err" => TExprKind::ResultMapErr { value: receiver_box, f: f_box },
                        "and_then" => TExprKind::ResultAndThen { value: receiver_box, f: f_box },
                        _ => TExprKind::ResultUnwrapOrElse { value: receiver_box, f: f_box },
                    };
                    // `unwrap_or_else` answers the payload itself, not a new
                    // `Result`: its type is the closure's return, so the
                    // instantiation above only named the payload's row.
                    let ty = if name == "unwrap_or_else" { out_ty } else { Ty::Adt(out_def) };
                    return Ok(TExpr { ty, span, kind });
                }
            }
            // A string's own methods: the two a build script reads a version out
            // of, and the two views a parser reads text with. `str` is a
            // primitive here and no impl declares these, so they are resolved
            // beside `len()` and a `Vec`'s methods.
            Ty::Str => {
                if let ("as_bytes", 0) = (name, args.len()) {
                    return Ok(TExpr {
                        ty: Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false },
                        span,
                        kind: TExprKind::StrAsBytes(Box::new(receiver_expr)),
                    });
                }
                // `chars` and `bytes` are the `for` heads `check_for` reads.
                // Reaching one here means it was written as a value, which this
                // build has no iterator type to hand back.
                if let ("chars" | "bytes", 0) = (name, args.len()) {
                    refusal(
                        self.diags,
                        span,
                        &format!("`{name}()` outside a `for` loop (this build iterates a `&str` in a loop's head rather than returning an iterator)"),
                    );
                    return Err(());
                }
                if let ("trim", 0) = (name, args.len()) {
                    return Ok(TExpr { ty: Ty::Str, span, kind: TExprKind::StrTrim(Box::new(receiver_expr)) });
                }
                if let ("starts_with" | "ends_with" | "contains", 1) = (name, args.len()) {
                    let kind = match name { "starts_with" => 0u8, "ends_with" => 1u8, _ => 2u8 };
                    let pat = self.check_expr(&args[0], Some(Ty::Str))?;
                    return Ok(TExpr { ty: Ty::Bool, span, kind: TExprKind::StrTest { base: Box::new(receiver_expr), pat: Box::new(pat), kind } });
                }
                if let ("split", 1) = (name, args.len()) {
                    return self.str_split(receiver_expr, &args[0], span);
                }
                if let ("replace", 2) = (name, args.len()) {
                    let from = self.check_expr(&args[0], Some(Ty::Str))?;
                    let to = self.check_expr(&args[1], Some(Ty::Str))?;
                    return Ok(TExpr {
                        ty: Ty::String,
                        span,
                        kind: TExprKind::StrReplace { base: Box::new(receiver_expr), from: Box::new(from), to: Box::new(to) },
                    });
                }
                if let ("to_string", 0) = (name, args.len()) {
                    return Ok(TExpr { ty: Ty::String, span, kind: TExprKind::StrToString(Box::new(receiver_expr)) });

                }
                if let ("parse", 0) = (name, args.len()) {
                    let Some(prelude) = self.store.prelude else { return Err(()) };
                    // The width is what the expectation asks for: `…parse().ok()`
                    // returned as an `Option<u32>` is a `u32`. Nothing here names a
                    // width, and nothing but an integer can be one, so the variable
                    // stays open until the expectation binds it. `fresh_var` pushes
                    // the cell it answers, so its index is the width to watch.
                    let width = self.vars.len() as u32;
                    let payload = self.fresh_var(false);
                    // A turbofish names the width instead of leaving it to the
                    // place the result goes: `"12".parse::<u128>()`. The written
                    // type has to be an integer, because that is what a width is.
                    if !type_args.is_empty() {
                        if type_args.len() != 1 {
                            self.diags.error(
                                Code::GENERIC_ARGS,
                                span,
                                format!(
                                    "method takes 1 generic argument but {} generic arguments were supplied",
                                    type_args.len()
                                ),
                            );
                            return Err(());
                        }
                        let Some(written) = self.ty_of(&type_args[0], span) else { return Err(()) };
                        if !matches!(self.representative(written), Ty::Int(_)) {
                            self.diags.error(
                                Code::TYPE_MISMATCH,
                                span,
                                format!(
                                    "mismatched types: `parse` reads an integer, and the type argument is `{}`",
                                    self.shown(written)
                                ),
                            );
                            return Err(());
                        }
                        let _ = self.unify(payload, written);
                    }
                    let error = Ty::Adt(prelude.parse_error);
                    let result = self.res.app(prelude.result, vec![payload, error]);
                    return Ok(TExpr {
                        ty: result,
                        span,
                        kind: TExprKind::StrParse { value: Box::new(receiver_expr), width },
                    });
                }
            }
            // `char::is_ascii`: a Unicode scalar value below 0x80 is ASCII.
            Ty::Char if name == "is_ascii" && args.is_empty() => {
                let limit = TExpr { ty: Ty::Int(busty_store::IntTy::U32), span, kind: TExprKind::Int(0x7f) };
                return Ok(TExpr {
                    ty: Ty::Bool,
                    span,
                    kind: TExprKind::Binary(BinOp::Le, Box::new(receiver_expr), Box::new(limit)),
                });
            }
            // `char::to_lowercase` / `to_uppercase`: rustc answers an iterator
            // over the expansion, which also carries the multi-scalar cases
            // (`ß` to `SS`); this build answers the one-scalar mapping
            // through the floor's `lower_char`/`upper_char`, so a caller that
            // walks the iterator is refused by the ordinary lookup and the
            // divergence is the floor comment's, not a silent wrong answer.
            Ty::Char if (name == "to_lowercase" || name == "to_uppercase") && args.is_empty() => {
                let callee = if name == "to_lowercase" { self.res.builtins.char_lower } else { self.res.builtins.char_upper };
                let Some(callee) = callee else { return Err(()) };
                let arg = self.coerce(span, Ty::Char, receiver_expr)?;
                return Ok(TExpr {
                    ty: Ty::Char,
                    span,
                    kind: TExprKind::Call { callee, inst: Vec::new(), args: vec![arg] },
                });
            }
            // `String`'s own methods: the three a builder reads and the two that
            // hand out a view of what it holds. `String` is a built-in type here,
            // so no `impl` declares them.
            Ty::String => {
                let usize_ty = Ty::Int(IntTy::Usize);
                // A view of a temporary would be a pointer into a slot that is gone
                // when the view is used, which is rustc's E0716 for the same
                // program. This build has no temporary-lifetime rule, so the shape
                // is refused by name rather than given a fabricated place.
                let view_of = |receiver: &TExpr| -> Option<TPlace> {
                    match &receiver.kind {
                        TExprKind::Local(local) => Some(TPlace { local: *local, projections: Vec::new() }),
                        TExprKind::Read { place } => Some(place.clone()),
                        _ => None,
                    }
                };
                match (name, args.len()) {
                    ("len", 0) => {
                        return Ok(TExpr {
                            ty: usize_ty,
                            span,
                            kind: TExprKind::Len(Box::new(receiver_expr)),
                        });
                    }
                    ("is_empty", 0) => {
                        let len = TExpr { ty: usize_ty, span: receiver_expr.span, kind: TExprKind::Len(Box::new(receiver_expr)) };
                        let zero = TExpr { ty: usize_ty, span, kind: TExprKind::Int(0) };
                        return Ok(TExpr {
                            ty: Ty::Bool,
                            span,
                            kind: TExprKind::Binary(BinOp::Eq, Box::new(len), Box::new(zero)),
                        });
                    }
                    ("split", 1) => {
                        let Some(place) = view_of(&receiver_expr) else {
                            refusal(
                                self.diags,
                                span,
                                "`split` on a `String` that is not a place (the view would outlive the string)",
                            );
                            return Err(());
                        };
                        let view = TExpr {
                            ty: Ty::Str,
                            span: receiver_expr.span,
                            kind: TExprKind::StringView { base: place, bytes: false },
                        };
                        return self.str_split(view, &args[0], span);
                    }
                    ("as_str", 0) | ("as_bytes", 0) => {
                        let Some(place) = view_of(&receiver_expr) else {
                            refusal(
                                self.diags,
                                span,
                                &format!("`{name}` on a `String` that is not a place (the view would outlive the string)"),
                            );
                            return Err(());
                        };
                        let bytes = name == "as_bytes";
                        let ty = match bytes {
                            true => Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false },
                            false => Ty::Str,
                        };
                        return Ok(TExpr { ty, span, kind: TExprKind::StringView { base: place, bytes } });
                    }
                    ("replace", 2) => {
                        let view = match view_of(&receiver_expr) {
                            Some(place) => TExpr {
                                ty: Ty::Str,
                                span: receiver_expr.span,
                                kind: TExprKind::StringView { base: place, bytes: false },
                            },
                            None => TExpr {
                                ty: Ty::Str,
                                span: receiver_expr.span,
                                kind: TExprKind::StrViewOf { value: Box::new(receiver_expr), field: None },
                            },
                        };
                        let from = self.check_expr(&args[0], Some(Ty::Str))?;
                        let to = self.check_expr(&args[1], Some(Ty::Str))?;
                        return Ok(TExpr {
                            ty: Ty::String,
                            span,
                            kind: TExprKind::StrReplace { base: Box::new(view), from: Box::new(from), to: Box::new(to) },
                        });
                    }
                    ("push_str", 1) | ("push", 1) => {
                        // A write through the three words: the receiver has to be a
                        // place, and a mutable one. The place is the one the receiver
                        // was already read as — `s.push_str(..)` on `s: &mut String`
                        // writes through the reference, whose mutability the place
                        // walk reads from the `Deref` projection rather than from the
                        // binding.
                        let place = match view_of(&receiver_expr) {
                            Some(place) => place,
                            None => self.check_place(receiver)?.0,
                        };
                        self.check_place_can_write(&place, span, false)?;
                        let pushed = match name {
                            "push_str" => {
                                let value = self.check_expr(&args[0], Some(Ty::Str))?;
                                if self.representative(value.ty) != Ty::Str {
                                    self.diags.error(
                                        Code::TYPE_MISMATCH,
                                        span,
                                        format!("mismatched types: expected `&str`, found `{}`", self.shown(value.ty)),
                                    );
                                    return Err(());
                                }
                                TExprKind::StringPushStr { base: place, value: Box::new(value) }
                            }
                            _ => {
                                let value = self.check_expr(&args[0], Some(Ty::Char))?;
                                if self.representative(value.ty) != Ty::Char {
                                    self.diags.error(
                                        Code::TYPE_MISMATCH,
                                        span,
                                        format!("mismatched types: expected `char`, found `{}`", self.shown(value.ty)),
                                    );
                                    return Err(());
                                }
                                TExprKind::StringPushChar { base: place, value: Box::new(value) }
                            }
                        };
                        return Ok(TExpr { ty: Ty::Unit, span, kind: pushed });
                    }
                    _ => {}
                }
            }
            Ty::Option { elem } => {
                if let ("is_some" | "is_none", 0) = (name, args.len()) {
                    return Ok(TExpr {
                        ty: Ty::Bool,
                        span,
                        kind: TExprKind::OptionTag { value: Box::new(receiver_expr), negated: name == "is_none" },
                    });
                }
                if let ("unwrap", 0) = (name, args.len()) {
                    return Ok(TExpr {
                        ty: elem.ty(),
                        span,
                        kind: TExprKind::OptionUnwrap { value: Box::new(receiver_expr) },
                    });
                }
                if let ("unwrap_or", 1) = (name, args.len()) {
                    let elem_ty = elem.ty();
                    let default = self.check_expr_temp_ok(&args[0], Some(elem_ty))?;
                    let default = self.coerce(span, elem_ty, default)?;
                    return Ok(TExpr {
                        ty: elem_ty,
                        span,
                        kind: TExprKind::OptionUnwrapOr { option: Box::new(receiver_expr), default: Box::new(default) },
                    });
                }
                // `o.map(f)`: `Some(f(payload))` where there is a payload.
                if let ("map", 1) = (name, args.len()) {
                    let elem_ty = elem.ty();
                    let fresh = self.fresh_generic(span);
                    let hint = FnSig { params: vec![elem_ty], ret: fresh };
                    let f = match &args[0].kind {
                        ExprKind::Closure(payload) => {
                            let ClosureExpr { params, body, by_move, ret } = &**payload;
                            self.check_closure(args[0].span, params, body, *by_move, ret, Some(&hint))?
                        }
                        _ => self.check_expr(&args[0], None)?,
                    };
                    let Some(sig) = self.callable_sig(f.ty) else {
                        self.diags.error(Code::NOT_CALLABLE, span, format!("expected a closure, found `{}`", self.shown(f.ty)));
                        return Err(());
                    };
                    if sig.params.len() != 1 {
                        self.diags.error(
                            Code::CLOSURE_WRONG_ARG_COUNT,
                            span,
                            format!("this function takes {} argument{} but 0 were supplied", sig.params.len(), if sig.params.len() == 1 { "" } else { "s" }),
                        );
                        return Err(());
                    }
                    if !self.expr_diverges(&f) {
                        self.expect(span, elem_ty, Some(sig.params[0]))?;
                    }
                    let out_ty = self.expect(span, sig.ret, None)?;
                    let Some(out_elem) = ElemTy::of(self.representative(out_ty)) else {
                        refusal(self.diags, span, &format!("`map` on an `Option` whose function answers `{}` (this build has no `Option` of that payload)", self.shown(sig.ret)));
                        return Err(());
                    };
                    return Ok(TExpr {
                        ty: Ty::Option { elem: out_elem },
                        span,
                        kind: TExprKind::OptionMap { option: Box::new(receiver_expr), f: Box::new(f) },
                    });
                }
                // `o.and_then(f)`: `f(payload)` where there is a payload — the
                // closure answers an `Option`, and that option is the result.
                if let ("and_then", 1) = (name, args.len()) {
                    let elem_ty = elem.ty();
                    let fresh = self.fresh_generic(span);
                    let hint = FnSig { params: vec![elem_ty], ret: fresh };
                    let f = match &args[0].kind {
                        ExprKind::Closure(payload) => {
                            let ClosureExpr { params, body, by_move, ret } = &**payload;
                            self.check_closure(args[0].span, params, body, *by_move, ret, Some(&hint))?
                        }
                        _ => self.check_expr(&args[0], None)?,
                    };
                    let Some(sig) = self.callable_sig(f.ty) else {
                        self.diags.error(Code::NOT_CALLABLE, span, format!("expected a closure, found `{}`", self.shown(f.ty)));
                        return Err(());
                    };
                    if sig.params.len() != 1 {
                        self.diags.error(Code::CLOSURE_WRONG_ARG_COUNT, span, format!("this function takes {} argument{} but 0 were supplied", sig.params.len(), if sig.params.len() == 1 { "" } else { "s" }));
                        return Err(());
                    }
                    if !self.expr_diverges(&f) {
                        self.expect(span, elem_ty, Some(sig.params[0]))?;
                    }
                    // The hint's return is a fresh generic the closure body
                    // settles; `expect` against it keeps the variable, and the
                    // body's `Option` is what the result is. Read the body's
                    // answer through the generic's binding.
                    let _ = self.expect(span, sig.ret, None)?;
                    let out_ty = self.representative(sig.ret);
                    let Ty::Option { elem: out_elem } = out_ty else {
                        // The generic may still hold the closure's answer under
                        // a different variable: unify it with the answer type.
                        let answer = self.callable_sig(f.ty).map(|s| s.ret).unwrap_or(Ty::Unit);
                        let _ = self.unify(fresh, answer);
                        let out_ty = self.representative(fresh);
                        let Ty::Option { elem: out_elem } = out_ty else {
                            refusal(self.diags, span, &format!("`and_then` on an `Option` whose function answers `{}` (not an `Option`)", self.shown(out_ty)));
                            return Err(());
                        };
                        return Ok(TExpr { ty: Ty::Option { elem: out_elem }, span, kind: TExprKind::OptionAndThen { option: Box::new(receiver_expr), f: Box::new(f) } });
                    };
                    return Ok(TExpr { ty: Ty::Option { elem: out_elem }, span, kind: TExprKind::OptionAndThen { option: Box::new(receiver_expr), f: Box::new(f) } });
                }
                // `o.ok_or(e)`: `Ok(payload)` where there is a payload, else `Err(e)`.
                if let ("ok_or", 1) = (name, args.len()) {
                    let Some(prelude) = self.store.prelude else { return Err(()) };
                    let elem_ty = elem.ty();
                    let fresh = self.fresh_generic(span);
                    let err = self.check_expr_temp_ok(&args[0], Some(fresh))?;
                    // The argument fixes the fresh generic (a literal settles
                    // to its fallback through `expect`); an unbound generic
                    // would reach MIR as an `IntVar` payload.
                    // Settle the literal's open width first (rustc's fallback),
                    // then bind the generic to the argument's concrete type:
                    // `expect` against an open generic keeps the variable, and
                    // an unbound generic reaching MIR is an `IntVar` payload.
                    let _ = self.expect(span, err.ty, None)?;
                    let fresh_rep = self.representative(fresh);
                    let err_ty = match fresh_rep {
                        open @ (Ty::IntVar(_) | Ty::FloatVar(_) | Ty::GenVar(_)) => {
                            // The argument left the generic open (its own width
                            // unsettled): bind it to the argument's type, which
                            // `expect` settled to a concrete width above.
                            let concrete = self.representative(err.ty);
                            let _ = self.unify(fresh, concrete);
                            concrete
                        }
                        concrete => concrete,
                    };
                    let result = self.res.app(prelude.result, vec![elem_ty, err_ty]);
                    return Ok(TExpr { ty: result, span, kind: TExprKind::OptionOkOr { option: Box::new(receiver_expr), err: Box::new(err) } });
                }
                // `o.filter(|v| ..)`: the closure reads the payload by reference
                // and answers whether to keep it. rustc's bound is
                // `FnOnce(&T) -> bool`, and a closure written in place is checked
                // against exactly that.
                if let ("filter", 1) = (name, args.len()) {
                    let seen = match elem {
                        ElemTy::Adt(def) => Ty::Ref { def, mutable: false },
                        other => Ty::PrimRef { elem: other, mutable: false },
                    };
                    let hint = FnSig { params: vec![seen], ret: Ty::Bool };
                    let predicate = match &args[0].kind {
                        ExprKind::Closure(payload) => {
                            let ClosureExpr { params, body, by_move, ret } = &**payload;
                            self.check_closure(args[0].span, params, body, *by_move, ret, Some(&hint))?
                        }
                        _ => self.check_expr(&args[0], None)?,
                    };
                    let Some(sig) = self.callable_sig(predicate.ty) else {
                        self.diags.error(
                            Code::NOT_CALLABLE,
                            span,
                            format!("expected a closure, found `{}`", self.shown(predicate.ty)),
                        );
                        return Err(());
                    };
                    if sig.params.len() != 1 {
                        self.diags.error(
                            Code::CLOSURE_WRONG_ARG_COUNT,
                            span,
                            format!(
                                "this function takes {} argument{} but 0 were supplied",
                                sig.params.len(),
                                if sig.params.len() == 1 { "" } else { "s" }
                            ),
                        );
                        return Err(());
                    }
                    if !self.expr_diverges(&predicate) {
                        self.expect(span, seen, Some(sig.params[0]))?;
                        self.expect(span, Ty::Bool, Some(sig.ret))?;
                    }
                    return Ok(TExpr {
                        ty: Ty::Option { elem },
                        span,
                        kind: TExprKind::OptionFilter { option: Box::new(receiver_expr), predicate: Box::new(predicate) },
                    });
                }
                // `o.into_iter()`: the payload as a one-item vector, or none.
                if let ("into_iter", 0) = (name, args.len()) {
                    return Ok(TExpr {
                        ty: Ty::Vec { elem },
                        span,
                        kind: TExprKind::OptionIntoIter { option: Box::new(receiver_expr) },
                    });
                }
                // `o.unwrap_or_else(|| ..)`: the closure answers the payload's type,
                // and a closure whose body cannot return is the other way to write it
                // — `|| process::exit(1)` answers nothing at all.
                if let ("unwrap_or_else", 1) = (name, args.len()) {
                    let elem_ty = elem.ty();
                    // A closure written in place is checked against the signature
                    // rustc's bound gives it, which is where its return type comes
                    // from; a named one keeps its own and is unified below.
                    let hint = FnSig { params: Vec::new(), ret: elem_ty };
                    let closure = match &args[0].kind {
                        ExprKind::Closure(payload) => {
                            let ClosureExpr { params, body, by_move, ret } = &**payload;
                            self.check_closure(args[0].span, params, body, *by_move, ret, Some(&hint))?
                        }
                        _ => self.check_expr(&args[0], None)?,
                    };
                    let Some(sig) = self.callable_sig(closure.ty) else {
                        self.diags.error(
                            Code::NOT_CALLABLE,
                            span,
                            format!("expected a closure, found `{}`", self.shown(closure.ty)),
                        );
                        return Err(());
                    };
                    if !sig.params.is_empty() {
                        self.diags.error(
                            Code::CLOSURE_WRONG_ARG_COUNT,
                            span,
                            format!(
                                "this function takes {} argument{} but 0 were supplied",
                                sig.params.len(),
                                if sig.params.len() == 1 { "" } else { "s" }
                            ),
                        );
                        return Err(());
                    }
                    if !self.expr_diverges(&closure) {
                        self.expect(span, elem_ty, Some(sig.ret))?;
                    }
                    return Ok(TExpr {
                        ty: elem_ty,
                        span,
                        kind: TExprKind::OptionUnwrapOrElse { option: Box::new(receiver_expr), closure: Box::new(closure) },
                    });
                }
                if UNIMPLEMENTED_OPTION_METHODS.contains(&name) {
                    refusal(self.diags, span, &format!("an `Option` method this build does not implement (`{name}`)"));
                    return Err(());
                }
            }
            // `Option<&T>`: what `get` returns. `unwrap_or` reads the payload or
            // the default, and the two tags are the same question a `pop`'s
            // option asks.
            Ty::OptRef { elem, mutable } => {
                match (name, args.len()) {
                    ("is_some" | "is_none", 0) => {
                        return Ok(TExpr {
                            ty: Ty::Bool,
                            span,
                            kind: TExprKind::OptionTag { value: Box::new(receiver_expr), negated: name == "is_none" },
                        });
                    }
                    ("unwrap_or", 1) => {
                        // A struct's and an enum's reference is `&T`; a number's
                        // and a `bool`'s is the primitive one. `Option<&Point>`'s
                        // default was read as `&{number}` before this, which no
                        // program could write.
                        let default_ty = match elem {
                            ElemTy::Adt(def) => Ty::Ref { def, mutable },
                            other => Ty::PrimRef { elem: other, mutable },
                        };
                        let default = self.check_expr_temp_ok(&args[0], Some(default_ty))?;
                        let default = self.coerce(span, default_ty, default)?;
                        return Ok(TExpr {
                            ty: default_ty,
                            span,
                            kind: TExprKind::UnwrapOr {
                                value: Box::new(receiver_expr),
                                default: Box::new(default),
                            },
                        });
                    }
                    _ => {}
                }
            }
            // An integer's own methods. `wrapping_*` is arithmetic at the type's
            // own width with the overflow defined away, `checked_*` reports the
            // overflow as an empty option, and the two zero counts are what a bit
            // scan is written with.
            Ty::Int(int) => {
                // `abs`/`unsigned_abs` are signed-only in rustc: on an unsigned
                // receiver they are not methods at all (E0599 there, and here).
                let op = IntMethod::of(name).filter(|op| {
                    !matches!(op, IntMethod::Abs | IntMethod::UnsignedAbs) || int.signed()
                });
                if let Some(op) = op {
                    if args.len() != op.arity() {
                        self.diags.error(
                            Code::WRONG_ARG_COUNT,
                            span,
                            format!(
                                "this function takes {} argument{} but {} {} supplied",
                                op.arity(),
                                if op.arity() == 1 { "" } else { "s" },
                                args.len(),
                                if args.len() == 1 { "was" } else { "were" }
                            ),
                        );
                        return Err(());
                    }
                    let value = match self.representative(receiver_expr.ty) {
                        Ty::PrimRef { elem, .. } => TExpr {
                            ty: elem.ty(),
                            span: receiver_expr.span,
                            kind: TExprKind::Deref(Box::new(receiver_expr)),
                        },
                        _ => receiver_expr,
                    };
                    let arg = match op.arity() {
                        0 => None,
                        _ => {
                            // A shift's count is a `u32` and every other method's
                            // argument is the receiver's own type, which is rustc's
                            // signature for each of them.
                            let arg_ty = match op {
                                IntMethod::WrappingShl
                                | IntMethod::WrappingShr
                                | IntMethod::RotateLeft
                                | IntMethod::RotateRight => Ty::Int(IntTy::U32),
                                _ => Ty::Int(int),
                            };
                            let arg = self.check_expr(&args[0], Some(arg_ty))?;
                            Some(Box::new(self.coerce(span, arg_ty, arg)?))
                        }
                    };
                    let ty = match op {
                        IntMethod::TrailingZeros | IntMethod::LeadingZeros | IntMethod::Ilog10 => Ty::Int(IntTy::U32),
                        IntMethod::UnsignedAbs => Ty::Int(int.unsigned()),
                        _ if op.checked() => Ty::Option { elem: ElemTy::Int(int) },
                        _ => Ty::Int(int),
                    };
                    return Ok(TExpr { ty, span, kind: TExprKind::IntMethod { op, value: Box::new(value), arg } });
                }
            }
            Ty::Float(float) => {
                if let Some(op) = FloatMethod::of(name) {
                    if !args.is_empty() {
                        self.diags.error(
                            Code::WRONG_ARG_COUNT,
                            span,
                            format!("this function takes 0 arguments but {} {} supplied", args.len(), if args.len() == 1 { "was" } else { "were" }),
                        );
                        return Err(());
                    }
                    let ty = match op {
                        FloatMethod::ToBits => Ty::Int(match float {
                            busty_store::FloatTy::F32 => IntTy::U32,
                            busty_store::FloatTy::F64 => IntTy::U64,
                        }),
                        FloatMethod::Abs => Ty::Float(float),
                    };
                    return Ok(TExpr { ty, span, kind: TExprKind::FloatMethod { op, value: Box::new(receiver_expr) } });
                }
                refusal(self.diags, span, &format!("a float method this build does not implement (`{name}`)"));
                return Err(());

            }
            // A trait object: the method is a slot in its vtable, and nothing here
            // names a concrete type. The table's order is the resolver's
            // `vtable_methods`, which is the same order the backend emits, so the
            // slot number is the whole contract.
            Ty::Dyn { def: trait_def, mutable, owned } => {
                return self.check_dyn_call(trait_def, mutable, owned, receiver_expr, receiver, receiver_local, name, name_span, args, span);
            }
            _ => {}
        }

        // A `HashMap`'s methods are the compiler's, exactly as a vector's are: the
        // table is a runtime's, and every answer it gives is a reference or an
        // `Option` over one, which a declared method could not name for a key and
        // a value that are still parameters of the prelude's struct.
        if let Some(checked) = self.check_map_method(receiver_expr.clone(), name, args, span) {
            return checked;
        }
        if let Some(checked) = self.check_btree_method(receiver_expr.clone(), name, args, span) {
            return checked;
        }
        if let Some(checked) = self.check_cow_method(receiver_expr.clone(), name, args, span) {
            return checked;
        }
        if let Some(entry_def) = self.btree_entry_def_of(receiver_expr.ty) {
            if let Some((entry_key, entry_value)) = self.res.decompose(Ty::Adt(entry_def)).and_then(|(_, args)| Some((args.first().copied()?, args.get(1).copied()?))) {
                return self.check_btree_entry_or_insert(receiver_expr, entry_key, entry_value, name, args, span);
            }
        }

        // The method is looked up on the receiver's own type, with two
        // dereferences tried before the call is refused: a `&T` names `T`, a
        // `Box<T>` names `T`, and a `Deref` impl names its `Target`. One level of
        // the last is the coercion rustc applies, and the only one this build
        // lowers.
        let mut through_user_deref = false;
        let (method, inst, base_ty) = 'lookup: loop {
            let base_ty = match receiver_ty {
                Ty::Ref { def, .. } => Ty::Adt(def),
                Ty::AppRef { app, .. } => Ty::App(app),
                // `&u64` is looked up as `u64`, the same rule the first `base_ty`
                // states: a borrow of a number is the number's own method set, and
                // `impl Step for u64 { fn bump(&mut self) }` is reached through it.
                Ty::PrimRef { elem, .. } => elem.ty(),
                Ty::Box(id) => match self.store.pointee_of(id) {
                    Some(pointee) => pointee,
                    None => Ty::Unit,
                },
                // `&Vec<T>`, `&Option<T>`, `&String`: the method is the pointee's.
                Ty::RefTo { pointee, .. } => match self.store.pointee_of(pointee) {
                    Some(pointee) => pointee,
                    None => Ty::Unit,
                },
                other => other,
            };
            match self.applicable_method(base_ty, name, span, true) {
                Lookup::Found(method, inst) => break (method, inst, base_ty),
                Lookup::Ambiguous(undetermined) => {
                    // Two impls of *one generic trait* at two argument lists on one
                    // type — `impl Extend<u8> for S` beside `impl Extend<i64> for S`
                    // — are picked by the written arguments, which is rustc's rule
                    // and the one the associated-function path already applies. The
                    // receiver alone cannot tell them apart, so the arguments are
                    // tried before this lookup is called ambiguous.
                    let fitting = self.candidates_by_args(base_ty, name, args, span, true);
                    if fitting.len() == 1 {
                        let method = fitting.into_iter().next().expect("one fitting candidate");
                        let inst = self.instance_of(&method, base_ty, span);
                        break (method, inst, base_ty);
                    }
                    // When the arguments fit none or several, two impls of one
                    // trait at two argument lists is a wall this build names
                    // rather than an E0034 "more than one impl of S" about a crate
                    // rustc accepts.
                    if let Some(trait_def) = self.one_generic_trait_at_args(base_ty, name) {
                        let trait_name = self.res.trait_name(self.store, trait_def);
                        refusal(
                            self.diags,
                            name_span,
                            &format!(
                                "a call to `{name}` of `{trait_name}` on a type the crate implements at more than one type argument, where the arguments do not pick one"
                            ),
                        );
                        return Err(());
                    }
                    let (code, message) = if undetermined {
                        (
                            Code::AMBIGUOUS_SELF_TYPE,
                            format!(
                                "type annotations needed: `{name}` on {} names more than one impl and nothing here picks one",
                                self.res.type_kind_name(base_ty)
                            ),
                        )
                    } else {
                        (
                            Code::MULTIPLE_APPLICABLE,
                            format!(
                                "multiple applicable items in scope: `{name}` is defined by more than one impl of {}",
                                self.res.type_kind_name(base_ty)
                            ),
                        )
                    };
                    self.diags.error(code, name_span, message);
                    return Err(());
                }
                Lookup::Missing => {
                    // A sequence's own `len`/`is_empty` are built in rather than
                    // declared, and the fast path that answers them runs before this
                    // loop, on the receiver as written. A receiver that reached
                    // `&str` through a user `Deref` (`self.pre.is_empty()` where
                    // `Prerelease: Deref<Target = str>`) was rewritten into a `deref`
                    // call by the loop above, so the same two methods are answered
                    // here, on the type the dereference produced.
                    if args.is_empty() {
                        if let Some(call) = self.sequence_len_call(receiver_expr.clone(), name, span) {
                            return Ok(call);
                        }
                    }
                    // One `Deref`/`DerefMut` level: `w.method()` on a wrapper
                    // implementing `Deref` runs the wrapper's own `deref` first, and
                    // `DerefMut` is the one that applies when the method needs a
                    // mutable receiver.
                    if !through_user_deref {
                        for mutable in [false, true] {
                            let Some((call, referent)) = self.deref_call(receiver_expr.clone(), base_ty, span, mutable) else {
                                continue;
                            };
                            // The target the resolved `Deref` row names is what the
                            // method is looked up on, whether that is a struct or
                            // `str`, the one unsized target a `Deref` may bind.
                            let search = match referent {
                                Ty::Adt(_) => referent,
                                Ty::Str => Ty::Str,
                                _ => continue,
                            };
                            // Only a dereference that actually finds the method is
                            // taken, and only one whose borrow the method's receiver
                            // fits: `Deref` is tried before `DerefMut`, a `&mut self`
                            // method needs the mutable one, and a wrapper with only
                            // the second must use it.
                            match self.applicable_method(search, name, span, true) {
                                Lookup::Found(found, _) => {
                                    let needs_mutable = matches!(found.receiver, Some(busty_syntax::ReceiverKind::MutRef));
                                    if needs_mutable && !mutable {
                                        continue;
                                    }
                                }
                                _ => continue,
                            }
                            receiver_expr = call;
                            receiver_ty = match referent {
                                Ty::Adt(def) => Ty::Ref { def, mutable },
                                other => other,
                            };
                            receiver_local = None;
                            through_user_deref = true;
                            continue 'lookup;
                        }
                    }
                    // A second wrapper: rustc walks as many `Deref` levels as it
                    // needs, this build walks one. The name exists, so the surface
                    // is what is missing — E0599 would name a method rustc finds.
                    if self
                        .deref_chain(base_ty)
                        .into_iter()
                        .skip(1)
                        .any(|beyond| matches!(self.applicable_method(beyond, name, span, true), Lookup::Found(..)))
                    {
                        refusal(
                            self.diags,
                            name_span,
                            "a method more than one wrapper deep through a user `Deref`",
                        );
                        return Err(());
                    }
                    let out_of_scope = self.res.out_of_scope_trait(self.store, base_ty, name, self.module);
                    let hint = match out_of_scope {
                        Some(trait_def) => format!(
                            ": the trait `{}` provides it and is not in scope here",
                            self.res.trait_name(self.store, trait_def)
                        ),
                        None => String::new(),
                    };
                    self.diags.error(
                        Code::NO_METHOD,
                        name_span,
                        format!(
                            "no method named `{name}` found for {} in the current scope{hint}",
                            self.res.type_kind_name(base_ty)
                        ),
                    );
                    return Err(());
                }
            }
        };
        self.require_unsafe_callee(method.def, span)?;
        if !self.res.method_visible(&method, self.module) {
            self.diags.error(Code::PRIVATE_METHOD, name_span, format!("method `{name}` is private"));
            return Err(());
        }
        let Some(kind) = method.receiver else {
            self.diags.error(
                Code::NO_METHOD,
                name_span,
                format!(
                    "no method named `{name}` found for {} in the current scope: it is an associated function and needs `::`",
                    self.res.type_kind_name(base_ty)
                ),
            );
            return Err(());
        };
        // A `&mut self` method takes the whole value, so a call on the owner of a
        // field a live loop is reading is the same borrow conflict a direct write
        // to that field is: rustc's E0502.
        if matches!(kind, busty_syntax::ReceiverKind::MutRef) {
            if let TExprKind::Local(local) | TExprKind::Read { place: TPlace { local, .. } } = &receiver_expr.kind {
                if self.frozen_roots.contains(local) {
                    let name = self.locals[*local as usize].name.clone();
                    self.diags.error(
                        Code::BORROW_CONFLICT,
                        span,
                        format!("cannot borrow `{name}` as mutable because it is also borrowed as immutable"),
                    );
                    return Err(());
                }
            }
        }
        let mut inst = inst;
        self.apply_written_type_args(&method, &mut inst, type_args, name_span)?;
        let shape = self.shape_of_sig(&method.sig, &inst);
        // The receiver is the callee's first parameter in the ABI, but a method
        // call's argument list never names it: this is the signature the written
        // arguments are checked against.
        let args_sig = FnSig { params: shape.params.iter().skip(1).copied().collect(), ret: shape.ret };
        let callee = method.def;
        let (receiver_expr, autoref) = match receiver_ty {
            // A reference receiver passes straight through when the method takes
            // one; a by-value method reached through a reference would move the
            // referent out, which rustc refuses (E0507) and this build cannot emit.
            // A borrow of a number passes through exactly as a borrow of a struct
            // does: `fn twice<S: Step>(s: &mut S)` called at `u64` has `s: &mut u64`,
            // and `s.bump()` is the method's own `&mut self` receiver, not a second
            // borrow of the binding.
            Ty::Ref { mutable, .. } | Ty::AppRef { mutable, .. } | Ty::PrimRef { mutable, .. } => match kind {
                busty_syntax::ReceiverKind::Value => {
                    self.diags.error(
                        Code::MOVE_OUT_OF_REF,
                        span,
                        format!(
                            "cannot move out of a reference in a call to `{name}`: `{}` is not `Copy`",
                            self.shown(receiver_ty)
                        ),
                    );
                    return Err(());
                }
                busty_syntax::ReceiverKind::Ref => (receiver_expr, None),
                busty_syntax::ReceiverKind::MutRef => {
                    if !mutable {
                        self.diags.error(
                            Code::BORROW_AS_MUTABLE,
                            span,
                            format!("cannot borrow the receiver as mutable, as it is behind a `&` reference"),
                        );
                        return Err(());
                    }
                    (receiver_expr, None)
                }
            },
            // A boxed receiver borrows the value on the heap: the box is walked
            // before the borrow, which MIR writes as the place's dereference.
            Ty::Box(_) => match kind {
                busty_syntax::ReceiverKind::Value => {
                    refusal(
                        self.diags,
                        span,
                        &format!("a by-value method receiver on a `Box` (`{name}`)"),
                    );
                    return Err(());
                }
                busty_syntax::ReceiverKind::Ref => (receiver_expr, Some(false)),
                busty_syntax::ReceiverKind::MutRef => {
                    if receiver_local.is_some() && self.is_place(receiver) {
                        let (place, _) = self.check_place(receiver)?;
                        self.check_place_can_write(&place, span, true)?;
                    }
                    (receiver_expr, Some(true))
                }
            },
            _ => match kind {
                busty_syntax::ReceiverKind::Value => {
                    match receiver_local {
                        Some(local) => {
                            self.move_out(local, span)?;
                        }
                        // Taking the value out of a field is the partial move the
                        // field read refuses; this build copies fields, so the
                        // callee would own a copy the caller still drops.
                        None if self.is_place(receiver) => {
                            refusal(self.diags, span, "a by-value method receiver on a place that is not a local (`w.n.take()`)");
                            return Err(());
                        }
                        // A temporary — `cell.lock().unwrap()` — owns nothing the
                        // caller drops, so the callee takes it as it stands.
                        None => {}
                    }
                    (receiver_expr, None)
                }
                // An autoref is a *borrow* of the receiver, so a value already moved
                // out cannot be borrowed: rustc's E0382, the same as any other use.
                busty_syntax::ReceiverKind::Ref => {
                    if let Some(local) = receiver_local {
                        self.use_place(local, span)?;
                    }
                    (receiver_expr, Some(false))
                }
                busty_syntax::ReceiverKind::MutRef => {
                    // A `&mut` borrow needs a place that may be written: a frozen
                    // binding is E0594, a field of one is named by the place, and a
                    // temporary gets rustc's mutable temporary.
                    if receiver_local.is_some() && self.is_place(receiver) {
                        let (place, _) = self.check_place(receiver)?;
                        self.check_place_can_write(&place, span, false)?;
                    }
                    (receiver_expr, Some(true))
                }
            },
        };
        let checked = self.check_args(&args_sig, args, span, &[])?;
        // A method that declares its own parameters carries its own bounds, and
        // they are answerable only now that the arguments have settled the types:
        // `format::<I: Integer>(7u8)` asks `u8: Integer`, which is what makes the
        // bound mean anything.
        self.check_own_bounds(&method, &inst, span)?;
        // A `core::fmt` leaf is lowered by the compiler, not emitted from the
        // prelude's placeholder body: the call becomes the intrinsic itself.
        if let Some(id) = self.res.builtins.methods.get(&callee).copied() {
            return Ok(TExpr {
                ty: args_sig.ret,
                span,
                kind: TExprKind::Intrinsic { id, receiver: Some(Box::new(receiver_expr)), args: checked },
            });
        }
        Ok(TExpr {
            ty: args_sig.ret,
            span,
            kind: TExprKind::MethodCall { callee, inst, receiver: Box::new(receiver_expr), autoref, args: checked },
        })
    }

    /// One level of the `Deref`/`DerefMut` coercion: the call to the impl's method
    /// and the type it hands back a reference to. `None` when the type has no such
    /// impl, or when the method's return type is not a reference.
    /// The type the last projection applies to: the box a `*place` stars, before
    /// the star is taken.
    fn place_type_before_last_deref(&self, place: &TPlace) -> Option<Ty> {
        let mut ty = self.locals.get(place.local as usize)?.ty;
        let last = place.projections.len().checked_sub(1)?;
        for projection in &place.projections[..last] {
            ty = self.project_type(ty, projection.clone())?;
        }
        Some(ty)
    }

    /// The type of a place, projection by projection: what a borrow of it points
    /// at, which is how `&arr` keeps the array's length while `&vec` has none.
    fn place_ty(&self, place: &TPlace) -> Option<Ty> {
        let mut ty = self.locals.get(place.local as usize)?.ty;
        for projection in &place.projections {
            ty = self.project_type(ty, projection.clone())?;
        }
        Some(ty)
    }

    /// One projection's result, for the walk above.
    fn project_type(&self, ty: Ty, projection: TProjection) -> Option<Ty> {
        match projection {
            TProjection::Deref => match self.representative(ty) {
                Ty::Box(id) => self.store.pointee_of(id),
                Ty::Ref { def, .. } => Some(Ty::Adt(def)),
                Ty::AppRef { app, .. } => Some(Ty::App(app)),
                Ty::Ptr(id) => self.store.pointee_of(id),
                Ty::RefTo { pointee, .. } => self.store.pointee_of(pointee),
                _ => None,
            },
            TProjection::Field(index) => {
                let (def, _) = self.decompose(self.representative(ty))?;
                self.res.layout(def)?.variants.first()?.fields.get(index as usize).copied()
            }
        }
    }

    /// Whether a field of this name is declared on the type, through its variants.
    fn field_reaches(&self, ty: Ty, field: &FieldName) -> bool {
        let Some((def, _)) = self.decompose(ty) else { return false };
        let Some(adt) = self.adt(def) else { return false };
        adt.field_index(0, field).is_some()
    }

    /// The target one user `Deref` level in, when the impl is this type's own:
    /// `deref_impl` matches by head, so a `W<i64>` would otherwise borrow the
    /// target of an `impl Deref for W<M>`.
    fn deref_target(&self, ty: Ty, mutable: bool) -> Option<Ty> {
        let row = self.res.deref_impl(ty, mutable)?;
        (row.self_ty == ty).then_some(row.target)
    }

    /// Every target reachable through user `Deref` impls, nearest first.
    fn deref_chain(&self, ty: Ty) -> Vec<Ty> {
        let mut chain = Vec::new();
        let mut current = ty;
        loop {
            let next = self.deref_target(current, false).or_else(|| self.deref_target(current, true));
            let Some(next) = next else { break };
            // A chain that comes back to a type it has already passed is a cycle,
            // and the types it visited are the whole reachable set.
            if next == ty || chain.contains(&next) {
                break;
            }
            chain.push(next);
            current = next;
        }
        chain
    }

    fn deref_call(&mut self, receiver: TExpr, base_ty: Ty, span: Span, mutable: bool) -> Option<(TExpr, Ty)> {
        let row = self.res.deref_impl(base_ty, mutable)?.clone();
        let name = match row.mutable {
            true => "deref_mut",
            false => "deref",
        };
        let Lookup::Found(method, inst) = self.applicable_method(base_ty, name, span, true) else {
            return None;
        };
        let shape = self.shape_of_sig(&method.sig, &inst);
        // The call's own type is what `deref` promises — a reference to the target,
        // which is `&str` when the target is `str` — and the row's target is what a
        // lookup is then made on.
        let call = TExpr {
            ty: shape.ret,
            span,
            kind: TExprKind::MethodCall {
                callee: method.def,
                inst,
                receiver: Box::new(receiver),
                autoref: Some(false),
                args: Vec::new(),
            },
        };
        Some((call, row.target))
    }

    /// Why an expression cannot be an array's element, for a refusal that names
    /// the actual problem rather than every element rule at once.
    fn element_refusal(&mut self, ty: Ty) -> &'static str {
        match self.representative(ty) {
            Ty::Adt(def) if self.res.layout(def).is_some_and(|layout| layout.is_zst()) => {
                "an array whose element is a zero-sized struct"
            }
            _ => "an array whose element is not a number, a bool, a struct or an enum",
        }
    }

    /// The element type of an expression that will sit inside an array or a slice.
    /// An unsuffixed literal stays an open variable here, the way rustc leaves it
    /// open: `let mut buf = [0; 4]; buf[i] = i * 3;` settles the element on `usize`
    /// from the write, and a fallback applied at the literal would have made it
    /// `i32` and refused that program.
    fn element_of(&mut self, ty: Ty) -> Option<ElemTy> {
        let ty = self.representative(ty);
        let elem = match ElemTy::of(ty) {
            Some(elem) => elem,
            // An instantiation is an element like any other: `MaybeUninit<u8>` is a
            // struct whose field is the payload's, and `[MaybeUninit<u8>; 40]` holds
            // that struct. An element carries a def, so the type is the instantiation
            // the def stands for rather than the open template — which is what makes
            // the array's size the instantiation's.
            None => match self.res.decompose(ty) {
                Some((def, args)) if !args.is_empty() => {
                    let instance = self.res.instantiate(self.store, def, &args)?;
                    ElemTy::Adt(instance)
                }
                _ => return None,
            },
        };
        // A zero-sized struct has no byte for an element to occupy, and `[3 x
        // void]` is not a type any backend lays out.
        if let ElemTy::Adt(def) = elem {
            if self.res.layout(def).is_some_and(|layout| layout.is_zst()) {
                return None;
            }
        }
        Some(elem)
    }

    /// Unify two array or slice elements, binding an open one to what it meets.
    fn unify_elem(&mut self, a: ElemTy, b: ElemTy) -> Option<ElemTy> {
        if a == b {
            return Some(a);
        }
        match (a, b) {
            (ElemTy::IntVar(i), ElemTy::IntVar(j)) => {
                self.vars[i as usize].bound = Some(Ty::IntVar(j));
                Some(b)
            }
            (ElemTy::IntVar(i), ElemTy::Int(t)) => {
                self.vars[i as usize].bound = Some(Ty::Int(t));
                Some(b)
            }
            (ElemTy::Int(t), ElemTy::IntVar(i)) => {
                self.vars[i as usize].bound = Some(Ty::Int(t));
                Some(a)
            }
            (ElemTy::FloatVar(i), ElemTy::FloatVar(j)) => {
                self.vars[i as usize].bound = Some(Ty::FloatVar(j));
                Some(b)
            }
            (ElemTy::FloatVar(i), ElemTy::Float(t)) => {
                self.vars[i as usize].bound = Some(Ty::Float(t));
                Some(b)
            }
            (ElemTy::Float(t), ElemTy::FloatVar(i)) => {
                self.vars[i as usize].bound = Some(Ty::Float(t));
                Some(a)
            }
            _ => None,
        }
    }

    /// A length against its bound. A written length takes `busty_store::MAX_ARRAY_LEN`
    /// — the longest array the backend lays out as elements — and a repeat's count
    /// takes `busty_store::MAX_REPEAT_LEN`, so `limit` is passed rather than read
    /// here, and `why` is the reason a user is given.
    fn array_len_ok(&mut self, len: u64, limit: u64, span: Span, what: &str, why: &str) -> bool {
        if len <= limit {
            return true;
        }
        refusal(self.diags, span, &format!("{what} longer than {limit} elements ({why})"));
        false
    }

    /// The elements a type lays out, the same measure `busty-resolve` applies to
    /// an ADT: an array's length times whatever its element holds, an ADT's fields
    /// summed. `llc` builds one node per element of the whole type, so `[P; 2]`
    /// with a 40000-element field in `P` is 80000 and not 2.
    /// Whether a struct or an enum owns a buffer anywhere inside it — a vector, an
    /// `Option`, or a map's table — through a field directly, or through a field of
    /// a struct that does.
    fn adt_owns_a_buffer(&self, def: DefId) -> bool {
        self.adt_owns_a_buffer_at(def, 0)
    }

    fn adt_owns_a_buffer_at(&self, def: DefId, depth: usize) -> bool {
        // A map's declared field is the block it allocated, so the walk below reads
        // a pointer and calls the type inert; the block still has to be given back,
        // which is the reason `owns_a_droppable` has an arm of its own too.
        if matches!(self.res.builtin_kind(def), Some((busty_store::BuiltinKind::HashMap, _))) {
            return true;
        }
        // A type that contains itself is refused at registration, so the walk only
        // has to survive a deep chain rather than a cycle.
        if depth > 16 {
            return false;
        }
        let Some(layout) = self.res.layout(def) else { return false };
        for member in layout.members() {
            match member {
                Ty::Vec { .. } | Ty::Option { .. } => return true,
                Ty::Adt(inner) if self.adt_owns_a_buffer_at(inner, depth + 1) => return true,
                _ => {}
            }
        }
        false
    }

    fn laid_out_elements(&mut self, ty: Ty) -> u64 {
        laid_out_shape(self.res, &mut *self.store, ty)
    }

    /// The bound applied to a type the checker *built* rather than read: a
    /// construction whose arguments inference settled, or an instance whose
    /// substitution composed one. `what` names the site, so a case can tell which
    /// check refused a program.
    fn instance_len_ok(&mut self, ty: Ty, span: Span, what: &str) -> bool {
        let elements = self.laid_out_elements(ty);
        if elements <= busty_store::MAX_ARRAY_LEN {
            return true;
        }
        refusal(
            self.diags,
            span,
            &format!(
                "{what} holding {elements} elements in total (more than the {} this backend lays out)",
                busty_store::MAX_ARRAY_LEN
            ),
        );
        false
    }

    /// The array a byte-string literal is: its bytes as a `[u8; N]` value. An empty
    /// `b""` is `[u8; 0]`, which no inference could give an element type, so the
    /// array is built here rather than through the literal's own check.
    fn byte_string_value(&mut self, bytes: &[u8], span: Span) -> Result<TExpr, ()> {
        let ty = Ty::Array { elem: ElemTy::Int(IntTy::U8), len: bytes.len() as u64 };
        if bytes.is_empty() {
            return Ok(TExpr { ty, span, kind: TExprKind::Array(Vec::new()) });
        }
        let literals: Vec<ExprTree> = bytes
            .iter()
            .map(|byte| ExprTree {
                span,
                kind: ExprKind::Int { value: (*byte as i128).into(), suffix: Some(IntTy::U8) },
            })
            .collect();
        self.check_expr(&ExprTree { span, kind: ExprKind::Array { elements: literals } }, Some(ty))
    }

    /// `[a, b, c]`: every element against the first (and against the expected
    /// array's element, when there is one).
    fn check_array_literal(&mut self, elements: &[ExprTree], expected: Option<Ty>, span: Span) -> Result<(Ty, TExprKind), ()> {
        if elements.is_empty() {
            refusal(self.diags, span, "an empty array literal `[]` (its element type cannot be inferred here)");
            return Err(());
        }
        if !self.array_len_ok(
            elements.len() as u64,
            busty_store::MAX_ARRAY_LEN,
            span,
            "an array literal",
            "the most this backend lays out",
        ) {
            return Err(());
        }
        let expected_elem = match expected.map(|ty| self.representative(ty)) {
            Some(Ty::Array { elem, .. }) => Some(elem.ty()),
            _ => None,
        };
        let first = self.check_expr(&elements[0], expected_elem)?;
        let mut checked = Vec::with_capacity(elements.len());
        checked.push(first);
        if let Some(mut elem) = self.element_of(checked[0].ty) {
            for element in &elements[1..] {
                let checked_one = self.check_expr(element, Some(elem.ty()))?;
                if let Some(settled) = self.element_of(checked_one.ty) {
                    elem = settled;
                }
                checked.push(checked_one);
            }
            // The literal is a place a length is written: `[P { .. }, P { .. }]`
            // with a 40000-element field in `P` is 80000 elements to the backend
            // however small the count of its elements is.
            let ty = Ty::Array { elem, len: checked.len() as u64 };
            let elements = self.laid_out_elements(ty);
            if elements > busty_store::MAX_ARRAY_LEN {
                refusal(
                    self.diags,
                    span,
                    &format!(
                        "an array literal holding {} elements in total (more than the {} this backend lays out)",
                        elements,
                        busty_store::MAX_ARRAY_LEN
                    ),
                );
                return Err(());
            }
            Ok((ty, TExprKind::Array(checked)))
        } else {
            let what = self.element_refusal(checked[0].ty);
            refusal(self.diags, span, what);
            Err(())
        }
    }

    /// `vec![...]`: the element type is the first element's (or the expected
    /// vector's for the empty form), and every element is checked against it.
    /// The repeat form's count is a `usize` this build folds only as a literal
    /// or a place it already reads — the same rule `[v; n]` takes.

    /// An array/vector element type, settled if it is still an open integer or
    /// float variable: rustc's fallback is `i32`/`f64` for a literal the
    /// position never constrained.
    fn settled_elem(&mut self, elem: ElemTy) -> ElemTy {
        match elem {
            ElemTy::IntVar(index) => {
                let rep = self.representative(Ty::IntVar(index));
                match ElemTy::of(rep) {
                    Some(ElemTy::Int(_)) => ElemTy::of(rep).unwrap(),
                    _ => ElemTy::Int(busty_store::IntTy::I32),
                }
            }
            ElemTy::FloatVar(index) => {
                let rep = self.representative(Ty::FloatVar(index));
                match ElemTy::of(rep) {
                    Some(ElemTy::Float(_)) => ElemTy::of(rep).unwrap(),
                    _ => ElemTy::Float(busty_store::FloatTy::F64),
                }
            }
            other => other,
        }
    }
    fn check_vec_lit(
        &mut self,
        elements: &[ExprTree],
        repeat: Option<&ExprTree>,
        expected: Option<Ty>,
        span: Span,
    ) -> Result<(Ty, TExprKind), ()> {
        let expected_elem = match expected.map(|ty| self.representative(ty)) {
            Some(Ty::Vec { elem }) => Some(elem.ty()),
            _ => None,
        };
        if let Some(count) = repeat {
            let value = self.check_expr(&elements[0], expected_elem.clone())?;
            let count = self.check_expr(count, Some(Ty::Int(IntTy::Usize)))?;
            let Some(elem) = self.element_of(value.ty).map(|e| self.settled_elem(e)) else {
                let what = self.element_refusal(value.ty);
                refusal(self.diags, span, what);
                return Err(());
            };
            let elem = match elem {
                ElemTy::IntVar(index) => {
                    let int = self.fresh_var(false);
                    self.unify(Ty::IntVar(index), int);
                    match ElemTy::of(self.representative(int)) {
                        Some(settled) => settled,
                        None => ElemTy::Int(busty_store::IntTy::I32),
                    }
                }
                ElemTy::FloatVar(index) => {
                    let float = self.fresh_var(true);
                    self.unify(Ty::FloatVar(index), float);
                    match ElemTy::of(self.representative(float)) {
                        Some(settled) => settled,
                        None => ElemTy::Float(busty_store::FloatTy::F64),
                    }
                }
                other => other,
            };
            let ty = Ty::Vec { elem };
            return Ok((ty, TExprKind::VecLit { elem, items: vec![value], repeat: Some(Box::new(count)) }));
        }
        if elements.is_empty() {
            let Some(elem) = expected_elem.and_then(|ty| ElemTy::of(ty)) else {
                self.diags.error(Code::TYPE_ANNOTATION_NEEDED, span, "type annotations needed: `vec![]` takes its element type from the place it is used".to_owned());
                return Err(());
            };
            let ty = Ty::Vec { elem };
            return Ok((ty, TExprKind::VecLit { elem, items: Vec::new(), repeat: None }));
        }
        let first = self.check_expr(&elements[0], expected_elem.clone())?;
        let Some(mut elem) = self.element_of(first.ty).map(|e| self.settled_elem(e)) else {
            let what = self.element_refusal(first.ty);
            refusal(self.diags, span, what);
            return Err(());
        };
        let mut checked = Vec::with_capacity(elements.len());
        checked.push(first);
        for element in &elements[1..] {
            let one = self.check_expr(element, Some(elem.ty()))?;
            if let Some(settled) = self.element_of(one.ty) {
                elem = settled;
            }
            checked.push(one);
        }
        // Coerce every element to the settled element type, as an array
        // literal's elements are read at it.
        let elem_ty = elem.ty();
        let mut coerced = Vec::with_capacity(checked.len());
        for one in checked {
            coerced.push(self.coerce(span, elem_ty, one)?);
        }
        let ty = Ty::Vec { elem };
        Ok((ty, TExprKind::VecLit { elem, items: coerced, repeat: None }))
    }

    /// The place a reference reads through, and its pointee's type. A `&mut [u8; 4]`
    /// parameter is a pointer to an array, and an index, a range and a length are
    /// asked of the array: one `Deref` projection is the referent's own place, which
    /// is what codegen already loads a `RefTo` through.
    fn read_through_reference(&mut self, base: &ExprTree) -> Result<(TPlace, Ty), ()> {
        let (mut place, ty) = self.check_place(base)?;
        match self.representative(ty) {
            Ty::RefTo { pointee, .. } => match self.store.pointee_of(pointee) {
                Some(pointee) => {
                    place.projections.push(TProjection::Deref);
                    Ok((place, pointee))
                }
                None => Ok((place, ty)),
            },
            _ => Ok((place, ty)),
        }
    }

    /// The place an index reads and the element type it produces.
    fn check_index_base(&mut self, base: &ExprTree, span: Span) -> Result<(TPlace, ElemTy), ()> {
        if !self.is_place(base) {
            refusal(self.diags, span, "an index into a temporary value");
            return Err(());
        }
        let (place, ty) = self.read_through_reference(base)?;
        match self.representative(ty) {
            Ty::Array { elem, .. } | Ty::Slice { elem, .. } | Ty::Vec { elem } => Ok((place, elem)),
            other => {
                refusal(
                    self.diags,
                    span,
                    &format!("indexing `{}`: only an array, a slice and a vector have an index", self.shown(other)),
                );
                Err(())
            }
        }
    }

    /// `&a[1..3]`: the base's place, the two ends (a missing end is the base's
    /// own length), and the element of the slice it makes.
    fn check_slice_range(&mut self, base: &ExprTree, index: &ExprTree, mutable: bool, span: Span) -> Result<TExpr, ()> {
        let ExprKind::Range { start, end, inclusive } = &index.kind else {
            unreachable!("check_slice_range is called on a range index only")
        };
        if !self.is_place(base) {
            refusal(self.diags, span, "a slice of a temporary value");
            return Err(());
        }
        let (place, ty) = self.read_through_reference(base)?;
        let is_str = matches!(self.representative(ty), Ty::Str);
        let elem = match self.representative(ty) {
            Ty::Array { elem, .. } | Ty::Slice { elem, .. } | Ty::Vec { elem } => elem,
            Ty::Str => ElemTy::Int(IntTy::U8),
            other => {
                refusal(
                    self.diags,
                    span,
                    &format!("slicing `{}`: only an array, a slice and a vector can be sliced", self.shown(other)),
                );
                return Err(());
            }
        };
        if is_str && mutable {
            refusal(self.diags, span, "slicing `&mut str` by range");
            return Err(());
        }
        if mutable {
            self.check_place_can_write(&place, span, false)?;
        }
        let usize_ty = Ty::Int(IntTy::Usize);
        let start = match start {
            Some(start) => Some(Box::new(self.check_expr(start, Some(usize_ty))?)),
            None => None,
        };
        let end = match end {
            Some(end) => Some(Box::new(self.check_expr(end, Some(usize_ty))?)),
            None => None,
        };
        Ok(TExpr {
            ty: if is_str { Ty::Str } else { Ty::Slice { elem, mutable } },
            span,
            kind: TExprKind::SliceRange { base: place, start, end, inclusive: *inclusive, elem },
        })
    }

    /// Declare a `for` loop's binding in a scope of its own, so it is invisible
    /// after the loop, and push that scope while the body is checked.
    fn open_loop_binding(&mut self, binding: &Option<(String, Span, bool)>, ty: Ty, span: Span, honour_mut: bool) -> LocalId {
        let scope = self.next_scope;
        self.next_scope += 1;
        let local = match binding {
            Some((name, _, mutable)) => {
                self.locals.push(LocalDecl {
                    name: name.clone(),
                    ty,
                    mutable: honour_mut && *mutable,
                    param: false,
                    span,
                    scope,
                    moved: false,
                    init: true,
                    assigned: true,
                    untyped: false,
                });
                (self.locals.len() - 1) as LocalId
            }
            // `_` binds nothing: a local with no name, so the body cannot reach it.
            None => {
                self.locals.push(LocalDecl {
                    name: String::new(),
                    ty,
                    mutable: false,
                    param: false,
                    span,
                    scope,
                    moved: false,
                    init: true,
                    assigned: true,
                    untyped: false,
                });
                (self.locals.len() - 1) as LocalId
            }
        };
        self.scopes.push(scope);
        local
    }

    /// `for x in … { … }`, over a range or over a slice. Both are lowered with the
    /// loop machinery `while` already uses; what is new is the step at the head
    /// `operand?`: the operand must be a `Result<T, E>` whose `E` is the enclosing
    /// body's own error type, and the expression's type is `T`.
    ///
    /// rustc reaches this through the `Try` trait and converts the error with
    /// `From`; this build has no trait impls for a std type, so the two error types
    /// have to be the same one and a program that would have converted is refused
    /// with the code rustc gives a `?` whose error does not convert.
    fn check_try(&mut self, inner: &ExprTree, span: Span) -> Result<TExpr, ()> {
        let operand = self.check_expr(inner, None)?;
        let ty = self.representative(operand.ty);
        let name = self.ty_text(ty);
        let not_a_result = |diags: &mut Diags| {
            diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                span,
                format!("the `?` operator can only be applied to a value of a type that implements `Try`: `{name}` does not"),
            );
        };
        let Some(prelude) = self.store.prelude else {
            refusal(self.diags, span, "the `?` operator in a crate compiled without the prelude");
            return Err(());
        };
        // An `Option` of this build's own — the payload of a `Split::next`, a
        // `Result::ok()` or an `ExitStatus::code` — is not an `Adt`, so it is
        // answered before the `Result` machinery asks for one.
        if let Ty::Option { elem } = ty {
            let ret = self.representative(self.ret);
            if !matches!(ret, Ty::Option { .. }) {
                self.diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    span,
                    "the `?` operator can only be used in a function that returns `Option` (or another type that implements `FromResidual`)",
                );
                return Err(());
            }
            let payload = self.expect(span, elem.ty(), None)?;
            return Ok(TExpr { ty: payload, span, kind: TExprKind::TryOption { operand: Box::new(operand) } });
        }
        // `core::fmt::Result` is a nominal enum the floor declares itself, not the
        // generic `Result`: it has no type arguments to decompose, and its payload
        // and error are `()` and its own `Err` field. A `fmt` method returns it and
        // `write!(f, …)?` carries it out, so it is answered here rather than by the
        // generic machinery below.
        if let Ty::Adt(def) = ty {
            let fmt_result = self.res.builtins.result;
            if fmt_result == Some(def) {
                if self.representative(self.ret) != Ty::Adt(def) {
                    refusal(self.diags, span, "the `?` operator in a body whose return type is not `core::fmt::Result`");
                    return Err(());
                }
                let ok = self.variant_index(def, "Ok").unwrap_or(0);
                let err = self.variant_index(def, "Err").unwrap_or(1);
                let payload = self
                    .variant_field_tys(def, &[], ok)
                    .and_then(|fields| fields.into_iter().next())
                    .unwrap_or(Ty::Unit);
                let kind = TExprKind::Try { operand: Box::new(operand), ok, err };
                return Ok(TExpr { ty: payload, span, kind });
            }
        }
        let Some((template, args)) = self.res.decompose(ty) else {
            not_a_result(self.diags);
            return Err(());
        };
        if template == prelude.option {
            // rustc propagates an `Option`'s `None` through the same operator,
            // through `FromResidual`. This build has the one shape, so a program
            // rustc accepts is refused by *name* rather than with the code that says
            // `?` cannot be used at all.
            refusal(self.diags, span, "the `?` operator on an `Option`");
            return Err(());
        }

        if template != prelude.result || args.len() != 2 {
            not_a_result(self.diags);
            return Err(());
        }
        let (value_ty, error_ty) = (args[0], args[1]);
        let ret = self.representative(self.ret);
        let Some((ret_template, ret_args)) = self.res.decompose(ret) else {
            self.diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                span,
                "the `?` operator can only be used in a function that returns `Result`".to_owned(),
            );
            return Err(());
        };
        // The body's return type is a type with variants that is not this build's
        // `Result` — an `Option`, say, which rustc propagates through the same
        // operator. Refused by name: `E0277` here would say rustc refuses a program
        // it compiles.
        if ret_template != prelude.result || ret_args.len() != 2 {
            refusal(self.diags, span, "the `?` operator in a body whose return type is not this build's `Result`");
            return Err(());
        }
        // The error types are compared as types, not unified: an open variable on
        // either side is a program whose error type the source has not written,
        // which is the `From` conversion this build does not have.
        if self.representative(error_ty) != self.representative(ret_args[1]) {
            self.diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                span,
                format!(
                    "the `?` operator could not convert the error: this build has no `From` impl, so the `Err` type must be the body's own (found `{}`, the body returns `{}`)",
                    self.shown(error_ty),
                    self.shown(ret_args[1])
                ),
            );
            return Err(());
        }
        let ok = self.variant_index(prelude.result, "Ok").unwrap_or(0);
        let err = self.variant_index(prelude.result, "Err").unwrap_or(1);
        let kind = TExprKind::Try { operand: Box::new(operand), ok, err };
        let ty = self.expect(span, value_ty, None)?;
        Ok(TExpr { ty, span, kind })
    }

    /// What a `for` loop over `ty` binds, when `ty` is a `ReadDir`: the
    /// `Result<DirEntry, Error>` its turns produce, and the two variant indices
    /// that tell the two apart.
    fn read_dir_result(&mut self, ty: Ty) -> Option<(Ty, u32, u32)> {
        let prelude = self.store.prelude?;
        let Ty::Adt(def) = ty else { return None };
        if def != prelude.read_dir {
            return None;
        }
        let args = [Ty::Adt(prelude.dir_entry), Ty::Adt(prelude.error)];
        let result = Ty::Adt(self.res.instantiate(self.store, prelude.result, &args)?);
        let ok = self.variant_index(prelude.result, "Ok")?;
        let err = self.variant_index(prelude.result, "Err")?;
        Some((result, ok, err))
    }

    /// `len()` and `is_empty()` on an array, a slice or a `&str`: the length is the
    /// array's own type or the sequence's fat pointer, and no trait here declares
    /// it, so the method is built into the compiler rather than written in source.
    /// Two callers ask — a receiver written as a sequence, and one that reached a
    /// sequence through a user `Deref` (`self.pre.is_empty()` on a
    /// `Prerelease: Deref<Target = str>`) — and they must get the same lowering, so
    /// the rule lives here rather than twice.
    /// The array target a `try_into` on a slice converts to, read off the type
    /// the position wants: the reference itself, or the `Ok` payload of the
    /// `Result` it wants. `(elem, len, mutable, target)` with `target` the
    /// reference type an `Ok` carries.
    fn slice_array_target(&self, ty: Ty) -> Option<(ElemTy, u64, bool, Ty)> {
        let ty = self.representative(ty);
        let candidate = match ty {
            Ty::RefTo { .. } => ty,
            _ => match self.decompose(ty) {
                Some((def, args)) if self.store.prelude.is_some_and(|p| p.result == def) && args.len() == 2 => {
                    self.representative(args[0])
                }
                _ => return None,
            },
        };
        if let Ty::RefTo { pointee, mutable } = candidate {
            if let Some(Ty::Array { elem, len }) = self.store.pointee_of(pointee).map(|t| self.representative(t)) {
                return Some((elem, len, mutable, candidate));
            }
        }
        None
    }

    /// `char::from_u32(v)`: `Some` of the scalar when `v` is one — at most
    /// `0x10FFFF` and outside the surrogate gap `0xD800..=0xDFFF` — and `None`
    /// otherwise. A `char` is a `u32` here, so the value is a cast; the
    /// argument is read twice (range, then value), sound for the pure
    /// expressions this is spelled with, the floor's own UTF-8 decode among
    /// them.
    fn char_from_u32(&mut self, value: TExpr, span: Span) -> Result<TExpr, ()> {
        let _prelude = self.store.prelude.ok_or(())?;
        let option_ty = Ty::Option { elem: ElemTy::Char };
        let u32_ty = Ty::Int(IntTy::U32);
        let num = |v: i128| TExpr { ty: u32_ty, span, kind: TExprKind::Int(v) };
        let cmp = |op: BinOp, hi: i128| TExpr {
            ty: Ty::Bool,
            span,
            kind: TExprKind::Binary(op, Box::new(value.clone()), Box::new(num(hi))),
        };
        let outside_gap = TExpr { ty: Ty::Bool, span, kind: TExprKind::Binary(BinOp::Or, Box::new(cmp(BinOp::Lt, 0xD800)), Box::new(cmp(BinOp::Gt, 0xDFFF))) };
        let valid = TExpr {
            ty: Ty::Bool,
            span,
            kind: TExprKind::Binary(BinOp::And, Box::new(outside_gap), Box::new(cmp(BinOp::Le, 0x10FFFF))),
        };
        let some = TExpr {
            ty: option_ty,
            span,
            kind: TExprKind::Some(Box::new(TExpr { ty: Ty::Char, span, kind: TExprKind::Cast { value: Box::new(value), to: Ty::Char } })),
        };
        let none = TExpr { ty: option_ty, span, kind: TExprKind::None { elem: ElemTy::Char } };
        Ok(TExpr {
            ty: option_ty,
            span,
            kind: TExprKind::If {
                cond: Box::new(valid),
                then: TBlock { stmts: Vec::new(), tail: Some(Box::new(some)), ty: option_ty, diverges: false },
                otherwise: Some(Box::new(none)),
            },
        })
    }

    /// The one impl method of `trait_def` for `self_ty` whose written trait
    /// arguments are the ones asked for — `From<RgbColor> for Color`, not the
    /// `From<AnsiColor>` beside it. A type may implement one trait at several
    /// argument lists, and picking by declaration order would call the wrong
    /// conversion; the header's arguments are the selection, the way a bound
    /// reads them. The instantiation itself is settled by `instance_of` from
    /// the self type, and an argument the self type does not carry (the `U`
    /// of `From<U>`) is settled by the checked argument that follows.
    fn conversion_method(
        &mut self,
        self_ty: Ty,
        trait_def: DefId,
        trait_args: &[Ty],
        name: &str,
        span: Span,
    ) -> Option<(busty_resolve::Method, Vec<Ty>)> {
        let headers: Vec<busty_resolve::ImplHeader> = self.res.implementers_of(self_ty, trait_def).cloned().collect();
        for header in &headers {
            if header.trait_args.len() != trait_args.len() {
                continue;
            }
            let fits = header.trait_args.iter().zip(trait_args).all(|(wrote, asked)| match wrote {
                Ty::Param(_) | Ty::ParamRef { .. } => true,
                other => self.representative(*other) == self.representative(*asked),
            });
            if !fits {
                continue;
            }
            let Some(method) = self
                .res
                .methods
                .iter()
                .find(|method| method.trait_def == Some(trait_def) && method.name == name && method.self_ty == header.self_ty)
                .cloned()
            else {
                continue;
            };
            let inst = self.instance_of(&method, self_ty, span);
            return Some((method, inst));
        }
        None
    }

    /// `x.into()`: the blanket `Into` is `From` read backwards, so the call is
    /// the `From` impl whose target is the type this position wants — read off
    /// the expected type, the one place the target is written. The primitive
    /// widening table and `String::from(&str)` are the same call spelled by
    /// the checker elsewhere (`u128::from`, the derived `Clone`); a target
    /// this position does not name is left to the ordinary lookup's refusal.
    fn into_call(
        &mut self,
        receiver: &ExprTree,
        span: Span,
        expected: Option<Ty>,
    ) -> Result<Option<TExpr>, ()> {
        let Some(target) = expected.map(|ty| self.representative(ty)) else { return Ok(None) };
        let receiver_expr = self.check_expr(receiver, None)?;
        let recv_ty = self.representative(receiver_expr.ty);
        if recv_ty == target {
            return Ok(Some(receiver_expr));
        }
        if target == Ty::String && recv_ty == Ty::Str {
            return Ok(Some(TExpr { ty: Ty::String, span, kind: TExprKind::StrToString(Box::new(receiver_expr)) }));
        }
        if let (Ty::Int(src), Ty::Int(dst)) = (recv_ty, target) {
            if primitive_from(src, dst) {
                let value = self.coerce(span, recv_ty, receiver_expr)?;
                return Ok(Some(TExpr { ty: target, span, kind: TExprKind::Cast { value: Box::new(value), to: target } }));
            }
        }
        let Some(from_def) = self.res.builtin_trait_def("From") else { return Ok(None) };
        if !self.res.implements_args(target, from_def, &[recv_ty], &[], &[]) {
            return Ok(None);
        }
        let Some((method, inst)) = self.conversion_method(target, from_def, &[recv_ty], "from", span) else {
            return Ok(None);
        };
        let sig = self.shape_of_sig(&method.sig, &inst);
        let Some(param) = sig.params.first().copied() else { return Ok(None) };
        let arg = self.coerce(span, param, receiver_expr)?;
        self.check_own_bounds(&method, &inst, span)?;
        if let Some(id) = self.res.builtins.methods.get(&method.def).copied() {
            return Ok(Some(TExpr { ty: sig.ret, span, kind: TExprKind::Intrinsic { id, receiver: None, args: vec![arg] } }));
        }
        Ok(Some(TExpr { ty: sig.ret, span, kind: TExprKind::Call { callee: method.def, inst, args: vec![arg] } }))
    }

    /// `x.as_ref()`: the view the position wants is the expected type, and the
    /// answers are the receiver's own view (`String` as `str`), itself
    /// (`&str` as `str`, `T` as `T` — the reflexive blanket), or the one
    /// `AsRef` impl the crate wrote for the receiver at that target. A target
    /// this position does not name is left to the ordinary lookup.
    fn as_ref_call(
        &mut self,
        receiver: &ExprTree,
        span: Span,
        expected: Option<Ty>,
    ) -> Result<Option<TExpr>, ()> {
        let Some(want) = expected.map(|ty| self.representative(ty)) else { return Ok(None) };
        let receiver_expr = self.check_expr(receiver, None)?;
        let recv_ty = self.representative(receiver_expr.ty);
        if recv_ty == want {
            return Ok(Some(receiver_expr));
        }
        if recv_ty == Ty::String && want == Ty::Str {
            let view = self.check_method_call(receiver, "as_str", span, &[], &[], span, Some(Ty::Str))?;
            return Ok(Some(view));
        }
        if recv_ty == Ty::Str && want == Ty::Str {
            return Ok(Some(receiver_expr));
        }
        // The trait argument the view names: `&str` is `AsRef<str>`'s `str`,
        // `&Path` is `AsRef<Path>`'s `Path`, a slice keeps its element.
        let target = match want {
            Ty::Ref { def, .. } => Ty::Adt(def),
            Ty::AppRef { app, .. } => Ty::App(app),
            Ty::PrimRef { elem, .. } => elem.ty(),
            other => other,
        };
        let base_ty = match recv_ty {
            Ty::Ref { def, .. } => Ty::Adt(def),
            Ty::AppRef { app, .. } => Ty::App(app),
            Ty::PrimRef { elem, .. } => elem.ty(),
            other => other,
        };
        let Some(asref_def) = self.res.builtin_trait_def("AsRef") else { return Ok(None) };
        if !self.res.implements_args(base_ty, asref_def, &[target], &[], &[]) {
            return Ok(None);
        }
        let Some((method, inst)) = self.conversion_method(base_ty, asref_def, &[target], "as_ref", span) else {
            return Ok(None);
        };
        let sig = self.shape_of_sig(&method.sig, &inst);
        self.check_own_bounds(&method, &inst, span)?;
        // The receiver is borrowed, as the ordinary path borrows a `&self`
        // place: the value stands, and the autoref says the callee takes its
        // reference.
        Ok(Some(TExpr {
            ty: sig.ret,
            span,
            kind: TExprKind::MethodCall { callee: method.def, inst, receiver: Box::new(receiver_expr), autoref: Some(false), args: Vec::new() },
        }))
    }

    /// `x.to_string()`: the blanket `ToString` is `Display` read as text, so
    /// the call is the format the macro would write — one `Display` part into
    /// an owned buffer sink, exactly `format!("{}", x)`. Only a receiver with
    /// a `Display` impl answers here; the leaves (`&str`, `String`, numbers)
    /// keep their own cheaper paths below, and a receiver with neither is
    /// left to the ordinary lookup's refusal.
    fn to_string_call(
        &mut self,
        receiver: &ExprTree,
        span: Span,
    ) -> Result<Option<TExpr>, ()> {
        let Some(formatter) = self.res.builtins.formatter else { return Ok(None) };
        let Some(display_def) = self.res.builtins.display else { return Ok(None) };
        let receiver_expr = self.check_expr(receiver, None)?;
        let recv_ty = self.representative(receiver_expr.ty);
        let base_ty = match recv_ty {
            Ty::Ref { def, .. } => Ty::Adt(def),
            Ty::AppRef { app, .. } => Ty::App(app),
            Ty::PrimRef { elem, .. } => elem.ty(),
            other => other,
        };
        if self.res.impl_method(base_ty, display_def, "fmt").is_none() {
            return Ok(None);
        }
        let parts = self.fmt_parts(receiver_expr, recv_ty, false, span)?;
        Ok(Some(TExpr {
            ty: Ty::String,
            span,
            kind: TExprKind::Fmt {
                target: TFmtTarget::Sink { kind: 0, formatter: Ty::Adt(formatter), panic: false },
                parts,
            },
        }))
    }

    /// `"text".char_indices()` / `.chars()`: the floor's own iterator types,
    /// constructed through their `from_text` constructors — an inherent
    /// `impl str` is not a shape registration accepts, so the checker spells
    /// the call. A `String` receiver reads through its view, as rustc's
    /// `Deref` reaches the same methods.
    fn str_iter_call(
        &mut self,
        receiver: &ExprTree,
        name: &str,
        span: Span,
    ) -> Result<Option<TExpr>, ()> {
        let def = match name {
            "char_indices" => self.res.builtins.char_indices,
            _ => self.res.builtins.chars,
        };
        let Some(def) = def else { return Ok(None) };
        let receiver_expr = self.check_expr(receiver, None)?;
        let text = match self.representative(receiver_expr.ty) {
            Ty::Str => receiver_expr,
            Ty::String => self.check_method_call(receiver, "as_str", span, &[], &[], span, Some(Ty::Str))?,
            _ => return Ok(None),
        };
        let Lookup::Found(method, inst) = self.applicable_method(Ty::Adt(def), "from_text", span, false) else {
            return Ok(None);
        };
        let sig = self.shape_of_sig(&method.sig, &inst);
        let Some(param) = sig.params.first().copied() else { return Ok(None) };
        let arg = self.coerce(span, param, text)?;
        self.check_own_bounds(&method, &inst, span)?;
        Ok(Some(TExpr { ty: sig.ret, span, kind: TExprKind::Call { callee: method.def, inst, args: vec![arg] } }))
    }

    /// `slice.try_into()` to the array reference the position wants: the length
    /// decides between `Ok` (the slice's data word, which is the array's
    /// address) and `Err`. The error payload is `()` where rustc's is
    /// `TryFromArrayError`: no type here names it, and the only reader of an
    /// `Err` this shape builds is `unwrap`, which panics on the tag alone.
    /// A receiver that is not a slice is not this call (`None`); a slice whose
    /// target type cannot be read here is refused by name.
    fn slice_try_into(
        &mut self,
        receiver: &ExprTree,
        span: Span,
        expected: Option<Ty>,
    ) -> Result<Option<TExpr>, ()> {
        let receiver_expr = self.check_expr(receiver, None)?;
        let Ty::Slice { elem, mutable: got_mut } = self.representative(receiver_expr.ty) else {
            return Ok(None);
        };
        let Some(target) = expected.and_then(|ty| self.slice_array_target(ty)) else {
            refusal(
                self.diags,
                span,
                "a `try_into` on a slice whose array target this build cannot read from the expected type (write the array reference the `Ok` payload carries)",
            );
            return Err(());
        };
        let (want_elem, len, want_mut, target_ty) = target;
        if want_elem != elem || (want_mut && !got_mut) {
            refusal(
                self.diags,
                span,
                &format!(
                    "a `try_into` from `{}` to `{}` (the elements or mutability do not agree)",
                    self.shown(receiver_expr.ty),
                    self.shown(target_ty)
                ),
            );
            return Err(());
        }
        let Some(prelude) = self.store.prelude else { return Ok(None) };
        let result_def = prelude.result;
        let inst = vec![target_ty, Ty::Unit];
        let result_ty = self.res.app(result_def, inst.clone());
        let cond = TExpr {
            ty: Ty::Bool,
            span,
            kind: TExprKind::Binary(
                BinOp::Eq,
                Box::new(TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Len(Box::new(receiver_expr.clone())) }),
                Box::new(TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Int(len as i128) }),
            ),
        };
        let data = TExpr {
            ty: target_ty,
            span,
            kind: TExprKind::SliceDataPtr { value: Box::new(receiver_expr) },
        };
        let ok = TExpr {
            ty: result_ty,
            span,
            kind: TExprKind::Struct { def: result_def, inst: inst.clone(), variant: Some(prelude.ok), fields: vec![data] },
        };
        let err = TExpr {
            ty: result_ty,
            span,
            kind: TExprKind::Struct {
                def: result_def,
                inst,
                variant: Some(prelude.err),
                fields: vec![TExpr { ty: Ty::Unit, span, kind: TExprKind::Unit }],
            },
        };
        Ok(Some(TExpr {
            ty: result_ty,
            span,
            kind: TExprKind::If {
                cond: Box::new(cond),
                then: TBlock { stmts: Vec::new(), tail: Some(Box::new(ok)), ty: result_ty, diverges: false },
                otherwise: Some(Box::new(err)),
            },
        }))
    }

    /// `slice.try_into().unwrap()`: the chain `itoa`'s signed formatting is
    /// written with, where the array reference the position wants is the
    /// `unwrap`'s own expected type. A length that disagrees panics where
    /// rustc's `unwrap` on the `Err` does.
    fn slice_try_into_unwrap(
        &mut self,
        receiver: &ExprTree,
        span: Span,
        expected: Option<Ty>,
    ) -> Result<Option<TExpr>, ()> {
        let ExprKind::MethodCall(inner) = &receiver.kind else { return Ok(None) };
        if inner.name != "try_into" || !inner.args.is_empty() {
            return Ok(None);
        }
        let Some(prelude) = self.store.prelude else { return Ok(None) };
        let _ = prelude;
        let receiver_expr = self.check_expr(&inner.receiver, None)?;
        let Ty::Slice { elem, mutable: got_mut } = self.representative(receiver_expr.ty) else {
            return Ok(None);
        };
        let Some(target) = expected.and_then(|ty| self.slice_array_target(ty)) else {
            refusal(
                self.diags,
                span,
                "a `try_into().unwrap()` on a slice whose array target this build cannot read from the expected type",
            );
            return Err(());
        };
        let (want_elem, len, want_mut, target_ty) = target;
        if want_elem != elem || (want_mut && !got_mut) {
            refusal(
                self.diags,
                span,
                &format!(
                    "a `try_into` from `{}` to `{}` (the elements or mutability do not agree)",
                    self.shown(receiver_expr.ty),
                    self.shown(target_ty)
                ),
            );
            return Err(());
        }
        let cond = TExpr {
            ty: Ty::Bool,
            span,
            kind: TExprKind::Binary(
                BinOp::Eq,
                Box::new(TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Len(Box::new(receiver_expr.clone())) }),
                Box::new(TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Int(len as i128) }),
            ),
        };
        let data = TExpr {
            ty: target_ty,
            span,
            kind: TExprKind::SliceDataPtr { value: Box::new(receiver_expr) },
        };
        let panic = TExpr {
            ty: Ty::Never,
            span,
            kind: TExprKind::Panic {
                message: "called `Result::unwrap()` on an `Err` value: TryFromArrayError(())".to_owned(),
            },
        };
        Ok(Some(TExpr {
            ty: target_ty,
            span,
            kind: TExprKind::If {
                cond: Box::new(cond),
                then: TBlock { stmts: Vec::new(), tail: Some(Box::new(data)), ty: target_ty, diverges: false },
                otherwise: Some(Box::new(panic)),
            },
        }))
    }

    /// The condition under which an integer `source` fits a `target` width, as
    /// a comparison in the `i128` domain both are cast into. A `u128` source
    /// cast to `i128` keeps its bit pattern, so its lower bound is clamped at
    /// zero (a pattern above `i128::MAX` reads negative and fails the clamp);
    /// a `u128` target has no upper bound a source can break.
    fn int_fits(&self, source: TExpr, source_ty: IntTy, target_ty: IntTy, span: Span) -> TExpr {
        let wide = |value: TExpr| TExpr {
            ty: Ty::Int(IntTy::I128),
            span,
            kind: TExprKind::Cast { value: Box::new(value), to: Ty::Int(IntTy::I128) },
        };
        let lit = |value: i128| TExpr { ty: Ty::Int(IntTy::I128), span, kind: TExprKind::Int(value) };
        let mut lo = target_ty.min();
        if source_ty == IntTy::U128 {
            lo = lo.max(0);
        }
        let ge = TExpr {
            ty: Ty::Bool,
            span,
            kind: TExprKind::Binary(BinOp::Ge, Box::new(wide(source.clone())), Box::new(lit(lo))),
        };
        if target_ty == IntTy::U128 {
            return ge;
        }
        let le = TExpr {
            ty: Ty::Bool,
            span,
            kind: TExprKind::Binary(BinOp::Le, Box::new(wide(source)), Box::new(lit(target_ty.max()))),
        };
        TExpr { ty: Ty::Bool, span, kind: TExprKind::Binary(BinOp::And, Box::new(ge), Box::new(le)) }
    }

    /// An integer receiver settled to its concrete width, or `None` when the
    /// receiver is not an integer at all. A literal with no suffix takes the
    /// fallback `i32`, as a cast's operand does.
    fn int_receiver(&mut self, receiver: &ExprTree, span: Span) -> Result<Option<(TExpr, IntTy)>, ()> {
        let value = self.check_expr(receiver, None)?;
        let ty = match self.representative(value.ty) {
            Ty::IntVar(_) => {
                self.unify(value.ty, Ty::Int(IntTy::I32));
                IntTy::I32
            }
            Ty::Int(int) => int,
            _ => return Ok(None),
        };
        let _ = span;
        Ok(Some((value, ty)))
    }

    /// The `Err` payload `try_into` answers is `()` where rustc's is
    /// `TryFromIntError`: the only readers of the `Err` this shape builds are
    /// `unwrap` and `expect`, which panic on the tag and name the error in
    /// their message, exactly as the slice sibling above does.
    fn int_try_into_result(
        &mut self,
        source: TExpr,
        source_ty: IntTy,
        target_ty: IntTy,
        span: Span,
    ) -> Result<TExpr, ()> {
        let Some(prelude) = self.store.prelude else { return Err(()) };
        let (result_def, ok, err) = (prelude.result, prelude.ok, prelude.err);
        let target = Ty::Int(target_ty);
        let inst = vec![target, Ty::Unit];
        let result_ty = self.res.app(result_def, inst.clone());
        let fits = self.int_fits(source.clone(), source_ty, target_ty, span);
        let converted = TExpr {
            ty: target,
            span,
            kind: TExprKind::Cast { value: Box::new(source), to: target },
        };
        let ok_value = TExpr {
            ty: result_ty,
            span,
            kind: TExprKind::Struct { def: result_def, inst: inst.clone(), variant: Some(ok), fields: vec![converted] },
        };
        let err_value = TExpr {
            ty: result_ty,
            span,
            kind: TExprKind::Struct {
                def: result_def,
                inst,
                variant: Some(err),
                fields: vec![TExpr { ty: Ty::Unit, span, kind: TExprKind::Unit }],
            },
        };
        Ok(TExpr {
            ty: result_ty,
            span,
            kind: TExprKind::If {
                cond: Box::new(fits),
                then: TBlock { stmts: Vec::new(), tail: Some(Box::new(ok_value)), ty: result_ty, diverges: false },
                otherwise: Some(Box::new(err_value)),
            },
        })
    }

    /// `int.try_into()`: a widening or same-width conversion always fits, a
    /// narrowing one is range-checked. The target width is read off the
    /// `Result` payload the position wants, as the slice sibling's length is.
    fn int_try_into(
        &mut self,
        receiver: &ExprTree,
        span: Span,
        expected: Option<Ty>,
    ) -> Result<Option<TExpr>, ()> {
        let Some((source, source_ty)) = self.int_receiver(receiver, span)? else { return Ok(None) };
        let Some(prelude) = self.store.prelude else { return Ok(None) };
        let target_ty = match expected.and_then(|ty| self.decompose(ty)) {
            Some((template, args)) if template == prelude.result && args.len() == 2 => match self.representative(args[0]) {
                Ty::Int(int) => Some(int),
                _ => None,
            },
            _ => None,
        };
        let Some(target_ty) = target_ty else {
            refusal(
                self.diags,
                span,
                "a `try_into` on an integer whose target type this build cannot read from the expected type",
            );
            return Err(());
        };
        Ok(Some(self.int_try_into_result(source, source_ty, target_ty, span)?))
    }

    /// `int.try_into().unwrap()` / `.expect(msg)`: the chain, where the target
    /// width is the payload type the position wants and a miss panics with the
    /// message rustc's `unwrap`/`expect` prints.
    fn int_try_into_unwrap_expect(
        &mut self,
        receiver: &ExprTree,
        span: Span,
        expected: Option<Ty>,
        message: Option<String>,
        is_expect: bool,
    ) -> Result<Option<TExpr>, ()> {
        let ExprKind::MethodCall(inner) = &receiver.kind else { return Ok(None) };
        if inner.name != "try_into" || !inner.args.is_empty() {
            return Ok(None);
        }
        let Some((source, source_ty)) = self.int_receiver(&inner.receiver, span)? else { return Ok(None) };
        let target_ty = match expected.map(|ty| self.representative(ty)) {
            Some(Ty::Int(int)) => Some(int),
            _ => None,
        };
        let Some(target_ty) = target_ty else {
            refusal(
                self.diags,
                span,
                &format!(
                    "a `try_into().{}` on an integer whose target type this build cannot read from the expected type",
                    if is_expect { "expect" } else { "unwrap" }
                ),
            );
            return Err(());
        };
        let target = Ty::Int(target_ty);
        let fits = self.int_fits(source.clone(), source_ty, target_ty, span);
        let converted = TExpr {
            ty: target,
            span,
            kind: TExprKind::Cast { value: Box::new(source), to: target },
        };
        let text = match message {
            Some(message) => format!("{message}: TryFromIntError(())"),
            None => "called `Result::unwrap()` on an `Err` value: TryFromIntError(())".to_owned(),
        };
        let panic = TExpr { ty: Ty::Never, span, kind: TExprKind::Panic { message: text } };
        Ok(Some(TExpr {
            ty: target,
            span,
            kind: TExprKind::If {
                cond: Box::new(fits),
                then: TBlock { stmts: Vec::new(), tail: Some(Box::new(converted)), ty: target, diverges: false },
                otherwise: Some(Box::new(panic)),
            },
        }))
    }

    /// `arr.as_ptr()` / `arr.as_mut_ptr()` and the slice forms: the address of
    /// the first element. An array place is borrowed and the reference cast to
    /// the raw pointer (one word either way); a slice value's data word is
    /// read off it. Anything else is not this call.
    fn as_ptr_call(
        &mut self,
        receiver: &ExprTree,
        mutable: bool,
        span: Span,
        expected: Option<Ty>,
    ) -> Result<Option<TExpr>, ()> {
        if self.is_place(receiver) {
            if let Ok((place, ty)) = self.check_place(receiver) {
                let ty = self.representative(ty);
                match ty {
                    Ty::Array { elem, .. } => {
                        let to = Ty::RawPtr { elem, mutable };
                        let borrowed = TExpr {
                            ty: Ty::RefTo { pointee: self.store.intern_pointee(ty), mutable: false },
                            span: receiver.span,
                            kind: TExprKind::Borrow { place, mutable: false },
                        };
                        let ty = self.expect(span, to, expected)?;
                        return Ok(Some(TExpr { ty, span, kind: TExprKind::Cast { value: Box::new(borrowed), to } }));
                    }
                    Ty::Slice { elem, .. } => {
                        let read = TExpr { ty, span: receiver.span, kind: TExprKind::Read { place } };
                        let to = Ty::RawPtr { elem, mutable };
                        let data = TExpr { ty: to, span, kind: TExprKind::SliceDataPtr { value: Box::new(read) } };
                        let ty = self.expect(span, to, expected)?;
                        return Ok(Some(TExpr { ty, ..data }));
                    }
                    // `MaybeUninit<T>`'s own two: the address of its one field.
                    // A `*const T` over the type parameter is a shape no
                    // signature in the prelude can spell, so the checker reads
                    // them here on the prelude's own def — ryu's `d2s` writes
                    // both bounds through `vp_uninit.as_mut_ptr()` and reads
                    // them back with `assume_init`. The receiver reaches here
                    // as an instantiation clone (`Ty::Adt`) or an application,
                    // so the match is on the decomposed def, not the shape.
                    _ if self.store.prelude.is_some_and(|prelude| {
                        self.decompose(ty).is_some_and(|(def, _)| def == prelude.maybe_uninit)
                    }) => {
                        // The payload is the declared field's type with the
                        // application's arguments substituted in. Reading it
                        // off the template's own field row — rather than
                        // `field_of`, which would also judge the field's
                        // visibility from a body that is not the prelude's —
                        // keeps this a read of the prelude's shape, which is
                        // all the address needs.
                        let Some((def, args)) = self.decompose(ty) else { return Ok(None) };
                        // The template's own row, not the clone's: an
                        // instantiation clone's fields are already substituted
                        // (and keyed by the clone's def), so substituting the
                        // application's arguments into them would hand back
                        // the template parameter as-is.
                        let template = self.res.instance(def).map(|row| row.template).unwrap_or(def);
                        let Some(adt) = self.adt(template) else { return Ok(None) };
                        let Some(declared) = adt.variants.first().and_then(|variant| variant.fields.first()) else {
                            return Ok(None);
                        };
                        let field_ty = self.res.subst_shape(&mut *self.store, declared.ty, &args);
                        let field_ty = self.representative(field_ty);
                        let mut inner = place.clone();
                        inner.projections.push(TProjection::Field(0));
                        let to = Ty::RawPtr { elem: ElemTy::of(field_ty).unwrap_or(ElemTy::Int(IntTy::U8)), mutable };
                        let borrowed = TExpr {
                            ty: Ty::RefTo { pointee: self.store.intern_pointee(field_ty), mutable },
                            span: receiver.span,
                            kind: TExprKind::Borrow { place: inner, mutable },
                        };
                        let ty = self.expect(span, to, expected)?;
                        return Ok(Some(TExpr { ty, span, kind: TExprKind::Cast { value: Box::new(borrowed), to } }));
                    }
                    _ => {}
                }
            }
        }
        let value = self.check_expr(receiver, None)?;
        if let Ty::Slice { elem, .. } = self.representative(value.ty) {
            let to = Ty::RawPtr { elem, mutable };
            let data = TExpr { ty: to, span, kind: TExprKind::SliceDataPtr { value: Box::new(value) } };
            let ty = self.expect(span, to, expected)?;
            return Ok(Some(TExpr { ty, ..data }));
        }
        // A `RefTo` to an array — `b"0.0"` checks as one, ryu's pretty
        // printer reads it as `b"0.0".as_ptr()` — is already the address:
        // cast the reference itself, as the place arm casts a borrow.
        if let Ty::RefTo { pointee, .. } = self.representative(value.ty) {
            if let Some(Ty::Array { elem, .. }) = self.store.pointee_of(pointee).map(|ty| self.representative(ty)) {
                let to = Ty::RawPtr { elem, mutable };
                let ty = self.expect(span, to, expected)?;
                return Ok(Some(TExpr { ty, span, kind: TExprKind::Cast { value: Box::new(value), to } }));
            }
        }
        // An array *value* is a temporary with an address of its own: borrow
        // it and cast, exactly as the place arm above does for a named array.
        if let Ty::Array { elem, .. } = self.representative(value.ty) {
            let to = Ty::RawPtr { elem, mutable };
            let borrowed = TExpr {
                ty: Ty::RefTo { pointee: self.store.intern_pointee(value.ty), mutable: false },
                span: receiver.span,
                kind: TExprKind::TempRef { value: Box::new(value), mutable: false },
            };
            let ty = self.expect(span, to, expected)?;
            return Ok(Some(TExpr { ty, span, kind: TExprKind::Cast { value: Box::new(borrowed), to } }));
        }
        Ok(None)
    }

    /// `ptr.add(n)` / `ptr.offset(n)`: the same pointer `n` elements on.
    /// `add`'s count is a `usize`, `offset`'s an `isize`; the answer keeps the
    /// receiver's own pointer type, fat targets included (a slice pair cannot
    /// be offset here — the count is elements of the pointee, and the pair's
    /// length word is not the checker's to move).
    fn raw_ptr_offset_call(
        &mut self,
        receiver: &ExprTree,
        name: &str,
        argument: &ExprTree,
        span: Span,
        expected: Option<Ty>,
    ) -> Result<Option<TExpr>, ()> {
        let value = self.check_expr(receiver, None)?;
        let (mutable, elem) = match self.representative(value.ty) {
            Ty::RawPtr { mutable, elem } => (mutable, elem),
            _ => return Ok(None),
        };
        let _ = mutable;
        let count_ty = match name {
            "offset" | "wrapping_offset" => Ty::Int(IntTy::Isize),
            _ => Ty::Int(IntTy::Usize),
        };
        let count = self.check_expr(argument, Some(count_ty))?;
        let count = self.coerce(span, count_ty, count)?;
        // `sub(n)` is `add(-n)`: the count negated as the signed `isize` the
        // offset is taken in, so the one `PtrOffset` lowering serves both.
        let count = match name {
            "sub" | "wrapping_sub" => TExpr {
                ty: Ty::Int(IntTy::Isize),
                span: count.span,
                kind: TExprKind::Unary(busty_syntax::UnOp::Neg, Box::new(TExpr {
                    ty: Ty::Int(IntTy::Isize),
                    span: count.span,
                    kind: TExprKind::Cast { value: Box::new(count), to: Ty::Int(IntTy::Isize) },
                })),
            },
            _ => count,
        };
        let to = Ty::RawPtr { elem, mutable };
        let ty = self.expect(span, to, expected)?;
        Ok(Some(TExpr {
            ty,
            span,
            kind: TExprKind::PtrOffset { value: Box::new(value), count: Box::new(count) },
        }))
    }

    /// `ptr.cast::<T>()`: the pointer value renamed to `T`'s — mutability kept,
    /// the word moved nothing. A fat target (`*const [u8]`) is the slice pair
    /// the pointer already is when the receiver is fat.
    fn raw_ptr_cast_call(
        &mut self,
        receiver: &ExprTree,
        target_src: &TySrc,
        span: Span,
        expected: Option<Ty>,
    ) -> Result<Option<TExpr>, ()> {
        let value = self.check_expr(receiver, None)?;
        let (mutable, _) = match self.representative(value.ty) {
            Ty::RawPtr { mutable, elem } => (mutable, elem),
            Ty::Slice { .. } | Ty::Str => return Ok(None),
            _ => return Ok(None),
        };
        let Some(target) = self.ty_of(target_src, span) else { return Err(()) };
        let to = match self.representative(target) {
            Ty::Slice { elem, .. } => Ty::Slice { elem, mutable },
            // A pointer to an array is thin, and its pointee is the array
            // itself: carried as the pointee type a reference to the array
            // carries, so `&*ptr` names the array's place exactly.
            Ty::Array { .. } => Ty::Ptr(self.store.intern_pointee(target)),
            Ty::Str => Ty::Str,
            other => match ElemTy::of(other) {
                Some(elem) if !elem.is_open() => Ty::RawPtr { elem, mutable },
                _ => {
                    refusal(
                        self.diags,
                        span,
                        &format!("a raw pointer cast to `{}` (a raw pointer here is to a number, a bool, a struct or an enum)", self.shown(other)),
                    );
                    return Err(());
                }
            },
        };
        let ty = self.expect(span, to, expected)?;
        Ok(Some(TExpr { ty, span, kind: TExprKind::Cast { value: Box::new(value), to } }))
    }

    fn sequence_len_call(&mut self, receiver_expr: TExpr, name: &str, span: Span) -> Option<TExpr> {
        if !matches!(name, "len" | "is_empty") {
            return None;
        }
        if !matches!(self.representative(receiver_expr.ty), Ty::Array { .. } | Ty::Slice { .. } | Ty::Str) {
            return None;
        }
        let at = receiver_expr.span;
        let len = TExpr { ty: Ty::Int(IntTy::Usize), span: at, kind: TExprKind::Len(Box::new(receiver_expr)) };
        if name == "len" {
            return Some(len);
        }
        // `is_empty` is `len() == 0` on every sequence this build has.
        let zero = TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Int(0) };
        Some(TExpr { ty: Ty::Bool, span, kind: TExprKind::Binary(BinOp::Eq, Box::new(len), Box::new(zero)) })
    }

    /// The index of a variant in an enum, by name: the tag a `match` compares and
    /// the backend writes.
    fn variant_index(&self, def: DefId, name: &str) -> Option<u32> {
        let adt = self.res.adt(def)?;
        adt.variants.iter().position(|variant| variant.name == name).map(|index| index as u32)
    }

    fn check_for(
        &mut self,
        binding: &Option<(String, Span, bool)>,
        second: &Option<(String, Span, bool)>,
        iter: &ExprTree,
        body: &BodyTree,
        span: Span,
    ) -> Result<TExpr, ()> {
        let mut before = self.move_flags();
        let mut kind = if let Some(second) = second {
            // `for (k, v) in &map`: a map is the one iterable whose element is a
            // pair, and the pair is bound as two references into the table. The
            // iterable is `&map` (`into_iter` on a reference) or `map.iter()`,
            // which this build answers with that same borrow.
            let iterable = self.check_expr(iter, None)?;
            let (place, def) = match &iterable.kind {
                TExprKind::Borrow { place, .. } => match self.representative(iterable.ty) {
                    Ty::Ref { def, .. } => (place.clone(), def),
                    other => {
                        refusal(self.diags, span, &format!("a `for` loop over a pair in `{}`", self.shown(other)));
                        return Err(());
                    }
                },
                TExprKind::MapIter { map, .. } => match self.representative(iterable.ty) {
                    Ty::Adt(def) | Ty::Ref { def, .. } => (map.clone(), def),
                    other => {
                        refusal(self.diags, span, &format!("a `for` loop over a pair in `{}`", self.shown(other)));
                        return Err(());
                    }
                },
                TExprKind::BTreeIter { map, .. } => match self.representative(iterable.ty) {
                    Ty::Adt(def) | Ty::Ref { def, .. } => (map.clone(), def),
                    other => {
                        refusal(self.diags, span, &format!("a `for` loop over a pair in `{}`", self.shown(other)));
                        return Err(());
                    }
                },
                _ => {
                    refusal(
                        self.diags,
                        span,
                        &format!("a `for` loop over a pair in `{}` (a pair is what a `HashMap` iterates)", self.shown(iterable.ty)),
                    );
                    return Err(());
                }
            };
            if let Some((busty_store::BuiltinKind::BTreeMap, params)) = self.res.builtin_kind(def) {
                let (Some(&key), Some(&value)) = (params.first(), params.get(1)) else {
                    refusal(self.diags, span, "a `BTreeMap` instantiation with no key or no value");
                    return Err(());
                };
                let key_ty = match self.representative(key) {
                    Ty::Str => Ty::Str,
                    Ty::String => Ty::String,
                    other => match ElemTy::of(other) {
                        Some(elem) => Ty::PrimRef { elem, mutable: false },
                        None => {
                            refusal(self.diags, span, &format!("a `for` loop over a map keyed by `{}`", self.shown(other)));
                            return Err(());
                        }
                    },
                };
                let value_ty = match self.representative(value) {
                    Ty::Adt(def) => Ty::Ref { def, mutable: false },
                    other => match ElemTy::of(other) {
                        Some(elem) => Ty::PrimRef { elem, mutable: false },
                        None => {
                            refusal(self.diags, span, &format!("a `for` loop over a map of `{}` values", self.shown(other)));
                            return Err(());
                        }
                    },
                };
                let key_var = self.open_loop_binding(binding, key_ty, span, true);
                let value_var = self.open_loop_binding(&Some(second.clone()), value_ty, span, true);
                TExprKind::ForBTree {
                    key_var,
                    value_var,
                    map: Box::new(TExpr { ty: Ty::Adt(def), span: iterable.span, kind: TExprKind::BTreeIter { map: place, map_ty: Ty::Adt(def), index: 0 } }),
                    body: TBlock { stmts: Vec::new(), tail: None, ty: Ty::Unit, diverges: false },
                }
            } else {
            let Some((busty_store::BuiltinKind::HashMap, params)) = self.res.builtin_kind(def) else {
                refusal(self.diags, span, "a `for` loop over a pair in something that is not a `HashMap`");
                return Err(());
            };
            let (Some(&key), Some(&value)) = (params.first(), params.get(1)) else {
                refusal(self.diags, span, "a `HashMap` instantiation with no key or no value");
                return Err(());
            };
            let key_ty = match self.representative(key) {
                Ty::Str => Ty::Str,
                other => match ElemTy::of(other) {
                    Some(elem) => Ty::PrimRef { elem, mutable: false },
                    None => {
                        refusal(self.diags, span, &format!("a `for` loop over a map keyed by `{}`", self.shown(other)));
                        return Err(());
                    }
                },
            };
            let value_ty = match self.representative(value) {
                Ty::Adt(def) => Ty::Ref { def, mutable: false },
                other => match ElemTy::of(other) {
                    Some(elem) => Ty::PrimRef { elem, mutable: false },
                    None => {
                        refusal(self.diags, span, &format!("a `for` loop over a map of `{}` values", self.shown(other)));
                        return Err(());
                    }
                },
            };
            let key_var = self.open_loop_binding(binding, key_ty, span, true);
            let value_var = self.open_loop_binding(&Some(second.clone()), value_ty, span, true);
            TExprKind::ForMap {
                key_var,
                value_var,
                map: Box::new(TExpr { ty: Ty::Adt(def), span: iterable.span, kind: TExprKind::MapIter { map: place, map_ty: Ty::Adt(def) } }),
                body: TBlock { stmts: Vec::new(), tail: None, ty: Ty::Unit, diverges: false },
            }
            }
        } else {
            match &iter.kind {
            ExprKind::Range { start, end, inclusive } => {
                let (Some(start), Some(end)) = (start, end) else {
                    refusal(self.diags, span, "a `for` loop over a range with no start or no end");
                    return Err(());
                };
                let start = self.check_expr(start, None)?;
                let end = self.check_expr(end, Some(self.representative(start.ty)))?;
                let var_ty = self.representative(start.ty);
                if !matches!(var_ty, Ty::Int(_) | Ty::IntVar(_)) {
                    refusal(self.diags, span, &format!("a `for` loop over a range of `{}`", self.shown(var_ty)));
                    return Err(());
                }
                let start_ty = start.ty;
                let end = self.coerce(span, start_ty, end)?;
                let var = self.open_loop_binding(binding, var_ty, span, true);
                TExprKind::ForRange { var, start: Box::new(start), end: Box::new(end), inclusive: *inclusive, reversed: false, body: TBlock { stmts: Vec::new(), tail: None, ty: Ty::Unit, diverges: false } }
            }
            // `(start..end).rev()`: the range walked backwards, which is the
            // same counter stepping down from its last value. A `rev` on
            // anything else is not this arm and falls to the catch-all below.
            ExprKind::MethodCall(payload)
                if payload.args.is_empty() && payload.name == "rev" && matches!(payload.receiver.kind, ExprKind::Range { .. }) =>
            {
                let MethodCallExpr { receiver, .. } = &**payload;
                let ExprKind::Range { start, end, inclusive } = &receiver.kind else { unreachable!() };
                let (Some(start), Some(end)) = (start, end) else {
                    refusal(self.diags, span, "a `for` loop over a range with no start or no end");
                    return Err(());
                };
                let start = self.check_expr(start, None)?;
                let end = self.check_expr(end, Some(self.representative(start.ty)))?;
                let var_ty = self.representative(start.ty);
                if !matches!(var_ty, Ty::Int(_) | Ty::IntVar(_)) {
                    refusal(self.diags, span, &format!("a `for` loop over a range of `{}`", self.shown(var_ty)));
                    return Err(());
                }
                let start_ty = start.ty;
                let end = self.coerce(span, start_ty, end)?;
                let var = self.open_loop_binding(binding, var_ty, span, true);
                TExprKind::ForRange { var, start: Box::new(start), end: Box::new(end), inclusive: *inclusive, reversed: true, body: TBlock { stmts: Vec::new(), tail: None, ty: Ty::Unit, diverges: false } }
            }
            // `s.chars()` and `s.bytes()`: the two iterators a `&str` has here,
            // read as loop shapes rather than as values because this build has no
            // `Iterator` trait to carry one.
            ExprKind::MethodCall(payload)
                if payload.args.is_empty() && (payload.name == "chars" || payload.name == "bytes") =>
            {
                let MethodCallExpr { receiver, name, args, .. } = &**payload;
                // `a_string.chars()`: rustc reaches the `str` methods through
                // `Deref`, and this build reads the same two words off the string.
                // A `String` is read, never moved: the loop looks at its buffer, so
                // a program that uses the string after the loop is ordinary Rust.
                let string = match self.is_place(receiver) {
                    true => {
                        let (place, ty) = self.check_place(receiver)?;
                        match self.representative(ty) {
                            Ty::String => TExpr {
                                ty: Ty::Str,
                                span: receiver.span,
                                kind: TExprKind::StringView { base: place, bytes: false },
                            },
                            _ => TExpr { ty, span: receiver.span, kind: TExprKind::Read { place } },
                        }
                    }
                    false => self.check_expr(receiver, None)?,
                };
                if !matches!(self.representative(string.ty), Ty::Str) {
                    refusal(
                        self.diags,
                        span,
                        &format!(
                            "`{name}` on a `{}` (this build has it on `&str` and on a `String` that is a place)",
                            self.shown(string.ty)
                        ),
                    );
                    return Err(());
                }
                let body = TBlock { stmts: Vec::new(), tail: None, ty: Ty::Unit, diverges: false };
                if name == "chars" {
                    let var = self.open_loop_binding(binding, Ty::Char, span, false);
                    TExprKind::ForChars { var, string: Box::new(string), body }
                } else {
                    let bytes = TExpr {
                        ty: Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false },
                        span: string.span,
                        kind: TExprKind::StrAsBytes(Box::new(string)),
                    };
                    let var = self.open_loop_binding(binding, Ty::Int(IntTy::U8), span, false);
                    TExprKind::ForSlice { var, slice: Box::new(bytes), by_ref: false, body }
                }
            }
            _ => {
                let slice = self.check_expr(iter, None)?;
                if let Some((result, ok, err)) = self.read_dir_result(self.representative(slice.ty)) {
                    // A directory is consumed by its loop, once: the iterator is
                    // moved before the first turn rather than borrowed, so what the
                    // back edge may not do is move something *after* that point.
                    before = self.move_flags();
                    let var = self.open_loop_binding(binding, result, span, false);
                    let body = TBlock { stmts: Vec::new(), tail: None, ty: Ty::Unit, diverges: false };
                    TExprKind::ForReadDir { var, iter: Box::new(slice), result, ok, err, body }
                // `for x in v` over a vector by value: every element moves into the
                // binding and the buffer goes back to the allocator when the loop
                // ends. Reading `v` here is what moves it, so a later use of it is
                // rustc's E0382.
                } else if matches!(self.representative(slice.ty), Ty::Adt(def) if Some(def) == self.store.prelude.map(|p| p.split)) {
                    let var = self.open_loop_binding(binding, Ty::Str, span, false);
                    TExprKind::ForSplit { var, split: Box::new(slice), body: TBlock { stmts: Vec::new(), tail: None, ty: Ty::Unit, diverges: false } }
                } else if let Ty::Vec { elem } = self.representative(slice.ty) {
                    let var = self.open_loop_binding(binding, elem.ty(), span, false);
                    TExprKind::ForVec { var, vec: Box::new(slice), body: TBlock { stmts: Vec::new(), tail: None, ty: Ty::Unit, diverges: false } }
                } else {
                let elem = match self.representative(slice.ty) {
                    Ty::Slice { elem, mutable: false } => elem,
                    Ty::Slice { mutable: true, .. } => {
                        refusal(
                            self.diags,
                            span,
                            "a `for` loop over a `&mut [T]` (its elements would be copies here, so it is refused rather than compiled into a program that does not write back)",
                        );
                        return Err(());
                    }
                    other => {
                        refusal(
                            self.diags,
                            span,
                            &format!(
                                "a `for` loop over `{}` (this build iterates a range and a slice: `0..n`, `&arr`, and a slice)",
                                self.shown(other)
                            ),
                        );
                        return Err(());
                    }
                };
                // rustc binds `&T`, not `T`: a struct's element is bound by
                // reference so a write through the binding is refused exactly where
                // rustc refuses it rather than landing in a copy of the element. A
                // scalar element has no `&T` type in this build, and a copy of one
                // reads the same; the binding is made immutable so an assignment to
                // it cannot land in a copy and disappear.
                let (var_ty, by_ref) = match elem {
                    ElemTy::Adt(def) => (Ty::Ref { def, mutable: false }, true),
                    other => (other.ty(), false),
                };
                let var = self.open_loop_binding(binding, var_ty, span, by_ref);
                TExprKind::ForSlice { var, slice: Box::new(slice), by_ref, body: TBlock { stmts: Vec::new(), tail: None, ty: Ty::Unit, diverges: false } }
                }
            }
        }
        };
        // A loop reading a vector through `&v` holds a slice of the vector's
        // buffer for as long as the body runs: a `push` inside the body would move
        // that buffer, so the vector is frozen for the body's check.
        let frozen = match &kind {
            // A map walked by its loop is borrowed for the body's check: an
            // `insert` inside the body would rehash the table the walk is reading,
            // which rustc refuses as E0502 and which here would silently skip the
            // entries a growth moved.
            TExprKind::ForMap { map, .. } => match &map.kind {
                TExprKind::MapIter { map, .. } => Some(map.clone()),
                _ => None,
            },
            TExprKind::ForBTree { map, .. } => match &map.kind {
                TExprKind::BTreeIter { map, .. } => Some(map.clone()),
                _ => None,
            },
            TExprKind::ForSlice { slice, .. } => match &slice.kind {
                TExprKind::MakeSlice { place, .. } | TExprKind::SliceRange { base: place, .. } => {
                    let mut ty = self.locals[place.local as usize].ty;
                    for projection in &place.projections {
                        let TProjection::Field(index) = projection else { break };
                        let next = match self.representative(ty) {
                            Ty::Adt(def) => self.res.layout(def).and_then(|layout| layout.field_ty(*index)),
                            _ => None,
                        };
                        let Some(next) = next else { break };
                        ty = next;
                    }
                    match matches!(self.representative(ty), Ty::Vec { .. }) {
                        true => Some(place.clone()),
                        false => None,
                    }
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(place) = frozen.clone() {
            self.frozen_roots.push(place.local);
            self.frozen.push(place);
        }
        // The moves the loop's own iterator made are not back-edge moves: what the
        // loop reads once, before its first turn, cannot be moved a second time by
        // the second turn. A vector taken by value is exactly that case.
        let before = self.move_flags();
        let before_inits = self.init_flags();
        self.loops.push(LoopInfo { broken: false, break_flags: None, break_inits: None });
        let checked = self.check_block(body, Some(Ty::Unit), span);
        if frozen.is_some() {
            self.frozen.pop();
            self.frozen_roots.pop();
        }
        let info = self.loops.pop();
        let exits = info.as_ref().and_then(|info| info.break_flags.clone());
        let exit_inits = info.and_then(|info| info.break_inits);
        self.scopes.pop();
        let checked = checked?;
        let mut rebound: Vec<LocalId> = Vec::new();
        match &mut kind {
            TExprKind::ForRange { body, var, .. }
            | TExprKind::ForSlice { body, var, .. }
            | TExprKind::ForVec { body, var, .. }
            | TExprKind::ForChars { body, var, .. }
            | TExprKind::ForReadDir { body, var, .. } => {
                *body = checked;
                rebound.push(*var);
            }
            TExprKind::ForSplit { body, var, .. } => {
                *body = checked;
                rebound.push(*var);
            }
            TExprKind::ForMap { body, key_var, value_var, .. } | TExprKind::ForBTree { body, key_var, value_var, .. } => {
                *body = checked;
                rebound.extend([*key_var, *value_var]);
            }
            _ => unreachable!("check_for builds a for loop"),
        }
        // A `for` loop binds its variable afresh on every turn, so a body that
        // moves it has carried nothing across the back edge: `for e in v { take(e) }`
        // is a move per element, not a use after a move.
        for local in rebound {
            if let Some(decl) = self.locals.get_mut(local as usize) {
                decl.moved = false;
            }
        }
        self.moved_across_back_edge(&before, span)?;
        self.restore_move_flags(&before);
        self.restore_init_flags(&before_inits);
        if let Some(flags) = exits {
            self.merge_move_flags(&flags);
        }
        if let Some(flags) = exit_inits {
            self.merge_init_flags(&flags);
        }
        Ok(TExpr { ty: Ty::Unit, span, kind })
    }

    /// A place, with its projections and its type. `write` says whether the use
    /// writes (an assignment or a `&mut` borrow), which is what decides the
    /// mutability of the root binding and of every reference walked through.
    /// Where one of this body's captures lives: inside the environment the body
    /// was given, which is the local the shim's first parameter declared.
    fn capture_place(&self, access: CaptureAccess) -> TPlace {
        let env_local = self.closure.as_ref().map(|closure| closure.env_local).unwrap_or(0);
        let mut projections = vec![TProjection::Deref, TProjection::Field(access.field)];
        if access.by_ref {
            projections.push(TProjection::Deref);
        }
        TPlace { local: env_local, projections }
    }

    fn capture_of(&self, local: LocalId) -> Option<CaptureAccess> {
        self.closure
            .as_ref()?
            .accesses
            .iter()
            .find(|(id, _)| *id == local)
            .map(|(_, access)| *access)
    }

    /// The enclosing body's locals, as a closure may capture them: every binding
    /// visible at the closure's position, by name.
    fn visible_outer(&self) -> Vec<OuterLocal> {
        self.locals
            .iter()
            // The index is the local's own id: numbering the filtered list instead
            // captured whichever binding happened to sit at that position.
            .enumerate()
            .filter(|(_, local)| !local.param || local.scope == 0)
            .filter(|(_, local)| self.scopes.contains(&local.scope) || local.scope == 0)
            .map(|(index, local)| OuterLocal {
                local: index as LocalId,
                name: local.name.clone(),
                ty: local.ty,
                mutable: local.mutable,
                init: local.init,
            })
            .collect()
    }

    /// A name this body does not declare, looked up in the enclosing body: a hit is
    /// captured into this closure's environment, and the local it becomes is the
    /// place the body reads and writes from then on.
    ///
    /// The capture is by reference unless the closure was written `move`, which is
    /// rustc's rule: a closure that only reads borrows, one that writes borrows
    /// mutably, and `move` takes the value.
    fn capture(&mut self, name: &str, span: Span) -> Option<LocalId> {
        let Some(closure) = self.closure.as_ref() else { return None };
        let outer = closure.outer.iter().rev().find(|local| local.name == name)?;
        // A closure inside a closure would have to capture its parent's *capture*,
        // and a capture is a field of the parent's environment rather than a place
        // in the frame. rustc threads that through the parent's environment; this
        // build has no place to put it, so it says so instead of capturing the
        // wrong local.
        if closure.nested {
            refusal(self.diags, span, "a closure inside a closure that captures from the enclosing body");
            self.suppressed = true;
            return None;
        }
        // A capture of a binding no assignment has reached reads an uninitialized
        // slot, which is E0381 exactly where rustc reports it: at the use.
        if !outer.init {
            let name = outer.name.clone();
            self.diags.error(
                Code::USE_OF_UNINITIALIZED,
                span,
                format!("used binding `{name}` isn't initialized"),
            );
            self.suppressed = true;
            return None;
        }
        let (ty, mutable) = (outer.ty, outer.mutable);
        let by_move = closure.by_move;
        // A capture is writable when the variable it came from is `mut`: a `move`
        // closure writes its own copy, which is rustc's `FnMut` closure as well.
        let mutable_capture = mutable;
        let field = closure.captures.len() as u32;
        let source = outer.local;
        if let Some(closure) = self.closure.as_mut() {
            closure.sources.push(source);
            closure.captures.push(Capture { ty, by_ref: !by_move, mutable: false });
            closure.accesses.push((self.locals.len() as LocalId, CaptureAccess { field, by_ref: !by_move }));
        }
        let scope = *self.scopes.last().unwrap_or(&0);
        self.locals.push(LocalDecl {
            name: name.to_owned(),
            ty,
            mutable: mutable_capture,
            param: false,
            span,
            scope,
            moved: false,
            init: true,
            assigned: true,
            untyped: false,
        });
        Some((self.locals.len() - 1) as LocalId)
    }

    /// The call kind a binding's own declaration gives it: a closure binding's row,
    /// and a parameter's bound. A generic body is checked as the concrete program it
    /// becomes, so a parameter's type has already been substituted with the closure
    /// passed in — the bound is the only thing left that says what the call may do.
    fn declared_call_kind(&self, local: Option<LocalId>, instantiated: Option<CallKind>) -> Option<CallKind> {
        let local = local?;
        if !self.locals[local as usize].param {
            return instantiated;
        }
        // The parameter's type as the body *wrote* it — the item's signature with its
        // `Ty::Param`s, or a shim's with the environment in front of them — and the
        // bound is looked up in the item that declares those parameters. Reading the
        // signature of the wrong body is what made a call of a `FnOnce`-bounded
        // parameter inside a closure consume it once and then again: the ordinal is a
        // body-local count, so it is anchored at the *end* of the signature and the
        // environment, when there is one, falls out of the subtraction.
        let ordinal = self.locals[..=local as usize].iter().filter(|inner| inner.param).count() - 1;
        // The ordinal counts every parameter local, and a closure's first one is the
        // environment: anchoring the count at the *end* of the written list is what
        // makes the two line up, with or without an environment in front.
        let total = self.locals.iter().filter(|inner| inner.param).count();
        if !self.written_params.is_empty() {
            if let Some(index) = (self.written_params.len() + ordinal).checked_sub(total) {
                if let Some(Some(Ty::Param(generic))) = self.written_params.get(index) {
                    return self
                        .res
                        .params(self.param_owner)
                        .get(*generic as usize)
                        .and_then(|param| param.call.as_ref())
                        .map(|bound| bound.kind);
                }
            }
        }
        let sig = self.res.sig(self.owner)?;
        let position = (sig.params.len() + ordinal).checked_sub(total)?;
        match sig.params.get(position).copied() {
            Some(Ty::Param(generic)) => self
                .res
                .params(self.param_owner)
                .get(generic as usize)
                .and_then(|param| param.call.as_ref())
                .map(|bound| bound.kind),
            _ => instantiated,
        }
    }

    /// `f(…)` where `f` is a binding rather than a name: a closure, a function
    /// pointer, or a function item held in a local.
    fn check_value_call(&mut self, callee: &ExprTree, args: &[ExprTree], span: Span) -> Result<TExpr, ()> {
        // The call's own kind decides whether reading the callee moves it: a `Fn` or
        // `FnMut` call borrows the closure, and only a `FnOnce` one consumes it.
        let local = match &callee.kind {
            ExprKind::Path(payload) if payload.segments.len() == 1 => self.lookup_local(&payload.segments[0]),
            _ => None,
        };
        let instantiated = local.and_then(|local| match self.representative(self.locals[local as usize].ty) {
            Ty::Closure(id) => self.store.closures.get(id as usize).map(|row| row.kind),
            _ => None,
        });
        // What a call is allowed to do to its callee comes from the callee's own
        // declaration, not from what it was instantiated as: a parameter is held to
        // its bound, so `F: FnOnce` is moved out of by the call however `Fn`-like the
        // closure passed in reads, and `F: FnMut` asks for `mut` even when the
        // closure passed in only `Fn`s.
        let declared_kind = self.declared_call_kind(local, instantiated);
        let moved_before = local.is_some_and(|local| self.locals[local as usize].moved);
        let was = self.no_move;
        self.no_move = !matches!(declared_kind, Some(CallKind::FnOnce));
        let checked = self.check_expr(callee, None).map_err(|error| {
            self.no_move = was;
            error
        })?;
        self.no_move = was;
        let ty = self.representative(checked.ty);
        let sig = match ty {
            Ty::Closure(id) => {
                let Some(row) = self.store.closures.get(id as usize) else { return Err(()) };
                row.sig.clone()
            }
            Ty::FnPtr(id) => {
                let Some(sig) = self.store.fn_ptrs.get(id as usize) else { return Err(()) };
                sig.clone()
            }
            Ty::FnItem(def) => match self.res.sig(def).cloned() {
                Some(sig) => sig,
                None => {
                    self.diags.error(Code::NOT_CALLABLE, span, "expected function, found `()`");
                    return Err(());
                }
            },
            // A parameter bounded by `F: Fn(…) -> …` is callable at its bound's
            // signature, before the instantiation names the closure it is.
            Ty::Param(index) => match self.res.params(self.param_owner).get(index as usize).and_then(|param| param.call.clone()) {
                Some(bound) => FnSig {
                    params: bound.sig.params.clone(),
                    ret: bound.sig.ret,
                },
                None => {
                    self.diags.error(
                        Code::NOT_CALLABLE,
                        span,
                        format!("expected function, found `{}`", self.shown(ty)),
                    );
                    return Err(());
                }
            },
            other => {
                self.diags.error(
                    Code::NOT_CALLABLE,
                    span,
                    format!("expected function, found `{}`", self.shown(other)),
                );
                return Err(());
            }
        };
        // A `FnOnce` callee is consumed by the call. A parameter's move is recorded
        // here rather than left to `move_out`: the body is checked as the
        // instantiation it became, whose closure may be `Copy`, while the bound is
        // what says this call takes the parameter away. A second call is then
        // rustc's E0382, whatever the instantiation's type copies.
        if declared_kind == Some(CallKind::FnOnce) {
            if let Some(local) = local.filter(|local| self.locals[*local as usize].param) {
                let decl = &mut self.locals[local as usize];
                if decl.moved {
                    if moved_before {
                        let name = decl.name.clone();
                        self.diags.error(Code::USE_OF_MOVED, span, format!("use of moved value: `{name}`"));
                        return Err(());
                    }
                } else {
                    decl.moved = true;
                }
            }
        }
        // A `FnMut` callee is called through a mutable borrow of the binding: rustc
        // says E0596 when the binding is not `mut`. A `FnOnce` one is consumed instead,
        // and reading the callee already moved it.
        if declared_kind == Some(CallKind::FnMut) {
            if let ExprKind::Path(payload) = &callee.kind {
                let segments = &payload.segments;
                if let Some(name) = segments.first().filter(|_| segments.len() == 1) {
                    if let Some(local) = self.lookup_local(name) {
                        if !self.locals[local as usize].mutable {
                            self.diags.error(
                                Code::BORROW_AS_MUTABLE,
                                span,
                                format!("cannot borrow `{name}` as mutable, as it is not declared as mutable"),
                            );
                            return Err(());
                        }
                    }
                }
            }
        }
        // A closure's arity error is rustc's `E0057`; a call through a function
        // pointer or a function item is an ordinary function call and reports the
        // `E0061` a named function gets.
        if args.len() != sig.params.len() {
            let code = match ty {
                Ty::Closure(_) => Code::CLOSURE_WRONG_ARG_COUNT,
                _ => Code::WRONG_ARG_COUNT,
            };
            self.diags.error(
                code,
                span,
                format!(
                    "this function takes {} argument{} but {} {} supplied",
                    sig.params.len(),
                    if sig.params.len() == 1 { "" } else { "s" },
                    args.len(),
                    if args.len() == 1 { "was" } else { "were" }
                ),
            );
            return Err(());
        }
        let checked_args = self.check_args(&sig, args, span, &[])?;
        Ok(TExpr { ty: sig.ret, span, kind: TExprKind::CallValue { callee: Box::new(checked), args: checked_args } })
    }

    /// One closure expression: its signature, its captures and its own body.
    ///
    /// The body is checked as a body of its own whose owner is a function this pass
    /// synthesises (the closure's *shim*): that is what lets codegen emit it as an
    /// ordinary item, and it is why a closure adds one more body to the item pass
    /// rather than a second calling convention to every body.
    fn check_closure(
        &mut self,
        span: Span,
        params: &[busty_syntax::ClosureParamTree],
        body: &ExprTree,
        by_move: bool,
        annotated: &Option<TySrc>,
        expected: Option<&FnSig>,
    ) -> Result<TExpr, ()> {
        let mut sig = FnSig { params: Vec::with_capacity(params.len()), ret: Ty::Unit };
        let mut written: Vec<Option<Ty>> = Vec::with_capacity(params.len());
        for (index, param) in params.iter().enumerate() {
            let ty = match &param.ty {
                Some(ty) => match self.ty_of(ty, param.span) {
                    Some(ty) => ty,
                    None => return Err(()),
                },
                None => match expected.and_then(|sig| sig.params.get(index).copied()) {
                    Some(ty) => ty,
                    None => {
                        self.diags.error(
                            Code::TYPE_ANNOTATION_NEEDED,
                            param.span,
                            format!("type annotations needed: the parameter `{}` of this closure has no type", param.name),
                        );
                        return Err(());
                    }
                },
            };
            // The type as *written*, when it is a bare name of the item's generic
            // parameter: the substituted form is what the body is checked against, but
            // a call through such a parameter is decided by the bound that name
            // carries, which the substitution has erased.
            written.push(match &param.ty {
                Some(busty_syntax::TySrc::Named(name)) => self.res.param_index(self.param_owner, name).map(Ty::Param),
                Some(busty_syntax::TySrc::Path(segments)) if segments.len() == 1 => {
                    self.res.param_index(self.param_owner, &segments[0]).map(Ty::Param)
                }
                _ => None,
            });
            sig.params.push(ty);
        }
        if let Some(expected) = expected {
            if expected.params.len() != sig.params.len() {
                self.diags.error(
                    Code::TYPE_MISMATCH,
                    span,
                    format!(
                        "mismatched types: this closure takes {} parameter{} but `fn` with {} was expected",
                        sig.params.len(),
                        if sig.params.len() == 1 { "" } else { "s" },
                        expected.params.len()
                    ),
                );
                return Err(());
            }
        }
        let declared_ret = match annotated {
            Some(ty) => match self.ty_of(ty, span) {
                Some(ty) => Some(ty),
                None => return Err(()),
            },
            None => None,
        };
        let ret_hint = match (declared_ret, expected) {
            (Some(ty), _) => Some(ty),
            (None, Some(sig)) => Some(sig.ret),
            // Nothing declared it: the body's tail decides, and a `return` inside the
            // body has to unify with that decision rather than with `()`.
            (None, None) => Some(self.fresh_generic(span)),
        };
        if let (Some(declared), Some(expected)) = (declared_ret, expected) {
            // The expected return may still be an open generic the caller has
            // yet to settle (`catch_unwind`'s payload slot): the declared type
            // settles it, so unify rather than compare — an open slot is not a
            // type the declaration disagrees with.
            match self.unify(expected.ret, declared) {
                Some(_) => {}
                None => {
                    self.mismatch(span, expected.ret, declared)?;
                }
            }
        }

        // The shim: a real def, so the closure's body has an owner whose symbol the
        // creating body can take the address of. Its first parameter is the
        // environment, and it has none when there is nothing to capture — that is
        // what makes a non-capturing closure the same shape as a function pointer.
        let name = format!("{{closure@{}}}", self.owner_name);
        let interned = self.store.intern_str(&name);
        let shim = self.store.add_def(busty_store::DefRow {
            file: span.file,
            span_lo: span.lo,
            name: interned,
            kind: busty_store::def_kind::FN,
            sig: 0,
            parent: self.owner,
        });
        let env_name = format!("{{env@{}}}", self.owner_name);
        let interned = self.store.intern_str(&env_name);
        let env = self.store.add_def(busty_store::DefRow {
            file: span.file,
            span_lo: span.lo,
            name: interned,
            kind: busty_store::def_kind::STRUCT,
            sig: 0,
            parent: self.owner,
        });
        self.res.set_adt(env, busty_store::AdtDef {
            name: env_name.clone(),
            kind: AdtKind::Struct,
            variants: vec![busty_store::VariantDef {
                name: String::new(),
                fields: Vec::new(),
                tuple: true,
                named: false,
            }],
        });
        // The env pointer's type: `Ty::Ptr` over the environment's own type, which
        // is what lets a capture be an ordinary `Deref, Field, Deref` place.
        let env_ty = Ty::Adt(env);
        let env_ptr = Ty::Ptr(self.store.intern_pointee(env_ty));
        let id = self.store.add_closure(busty_store::ClosureRow {
            shim,
            env,
            sig: sig.clone(),
            kind: CallKind::Fn,
            captures: Vec::new(),
            name: name.clone(),
        });

        let mut outer_snapshot = self.visible_outer();
        // A closure written inside a closure sees its parent's captures by name too;
        // they are carried so the parent's environment is what a capture of a
        // capture is *reported* against, rather than reported as a missing name.
        if let Some(enclosing) = self.closure.as_ref() {
            for local in enclosing.outer.iter() {
                if !outer_snapshot.iter().any(|outer| outer.name == local.name) {
                    outer_snapshot.push(OuterLocal {
                        local: local.local,
                        name: local.name.clone(),
                        ty: local.ty,
                        mutable: local.mutable,
                        init: local.init,
                    });
                }
            }
        }
        // The inference state is shared with the enclosing body: a closure written
        // as a call's argument settles the same open generics and the same literal
        // variables its creator would have, and one index space is what makes that
        // one chain of resolution rather than two that disagree.
        // The signature is registered *before* the body is checked: a call of a
        // parameter inside the body reads the type the closure wrote for it, and the
        // bound that type names is what says whether the call consumes it.
        self.res.sigs.push(shim, FnSig { params: sig.params.clone(), ret: sig.ret });
        let outer_generic = self.generic.clone();
        let outer_vars = self.vars.clone();
        let mut sub = Checker {
            store: self.store,
            res: self.res,
            diags: self.diags,
            module: self.module,
            owner_name: name.clone(),
            ret: ret_hint.unwrap_or(Ty::Unit),
            // A closure body is written in the same generic scope as the body that
            // writes it: `let y: T = t;` inside a closure of `fn go<T>(t: T)` names
            // the item's parameter, and the shim's own parameter list has no `T`.
            subst: self.subst.clone(),
            self_ty: self.self_ty,
            owner: shim,
            prelude: self.prelude.clone(),
            owner_trait: self.owner_trait,
            param_owner: self.param_owner,
            written_params: written.clone(),
            generic: outer_generic,
            vars: outer_vars,
            locals: Vec::new(),
            scopes: vec![0],
            next_scope: 1,
            loops: Vec::new(),
            frozen: Vec::new(),
            frozen_roots: Vec::new(),
            suppressed: false,
            no_move: false,
            created_closures: Vec::new(),
            expanding_consts: Vec::new(),
            expanding_assoc_consts: Vec::new(),
            const_locals: Vec::new(),
            preset: Vec::new(),
            const_cycle: false,
            failed_consts: Vec::new(),
            in_const: false,
            qualified_consts: Vec::new(),
            // A closure body sees the `use` declarations of the blocks it is
            // written in. Its own scope list starts again at 0, so every
            // inherited scope is remapped to the closure's outermost one.
            use_scopes: self
                .use_scopes
                .iter()
                .map(|use_scope| BlockUse { scope: 0, ..use_scope.clone() })
                .collect(),
            closure: Some(ClosureBody {
                id,
                env,
                env_local: 0,
                outer: outer_snapshot,
                captures: Vec::new(),
                kind: CallKind::Fn,
                by_move,
                nested: self.closure.is_some(),
                accesses: Vec::new(),
                sources: Vec::new(),
            }),
            inner_closures: Vec::new(),
            // An `unsafe` block does not reach inside a closure: the closure is a
            // body of its own, and rustc asks it for its own `unsafe`.
            unsafe_depth: 0,
            temp_ref_ok: false,
        };
        // The environment, then the closure's own parameters.
        sub.locals.push(LocalDecl {
            name: "{env}".to_owned(),
            ty: env_ptr,
            mutable: false,
            param: true,
            span,
            scope: 0,
            moved: false,
            init: true,
            assigned: true,
            untyped: false,
        });
        let env_local = (sub.locals.len() - 1) as LocalId;
        if let Some(closure) = sub.closure.as_mut() {
            closure.env_local = env_local;
        }
        let mut param_ids = vec![env_local];
        for (param, ty) in params.iter().zip(sig.params.iter().copied()) {
            let scope = 0;
            sub.locals.push(LocalDecl {
                name: param.name.clone(),
                ty,
                mutable: param.mutable,
                param: true,
                span: param.span,
                scope,
                moved: false,
                init: true,
                assigned: true,
                untyped: false,
            });
            param_ids.push((sub.locals.len() - 1) as LocalId);
        }
        self.created_closures.push(id);
        let body_tree = BodyTree { stmts: Vec::new(), tail: Some(Box::new(body.clone())) };
        let checked_block = match sub.check_block(&body_tree, ret_hint, span) {
            Ok(block) => block,
            Err(()) => return Err(()),
        };
        if sub.diags.has_errors() {
            return Err(());
        }
        // A tail that cannot complete has no type to give: `expect` unified `!` with
        // the return slot and answered the slot, so reading the block's type back
        // would take the diverging arm for a value of the slot's type and leave the
        // slot open (`let a = || loop {};` is rustc's `fn() -> !`).
        let body_ty = checked_block.ty;
        // The body's value is the closure's value: a declared or expected return
        // type is what the tail must have, and it is the closure's return type.
        sig.ret = match ret_hint {
            Some(want) => {
                if body_ty != Ty::Never {
                    sub.unify(want, body_ty);
                }
                // The tail settles a return type nothing declared; a `return` that
                // bound it first wins only when there is no tail value at all. A
                // diverging tail settles the slot on `!` — leaving it open is the
                // E0282 the finaliser would report for a type the source never had to
                // name (`let a = || loop {};`).
                match sub.representative(want) {
                    Ty::GenVar(index) => {
                        if body_ty == Ty::Never {
                            if let Some(cell) = sub.generic.get_mut(index as usize) {
                                cell.0 = Some(Ty::Never);
                            }
                        }
                        body_ty
                    }
                    other => other,
                }
            }
            None => body_ty,
        };
        // The kind is what the body does to its captures: a write is `FnMut`, and a
        // capture the body moved out of is `FnOnce`. A `move` closure that only
        // reads is `Fn` like any other — its environment is *its own* copy, and
        // calling it borrows that copy, which is why rustc calls such a closure
        // twice without complaint.
        let (captures, mut kind, sources, accesses) = match sub.closure.take() {
            Some(closure) => (closure.captures, closure.kind, closure.sources, closure.accesses),
            None => (Vec::new(), CallKind::Fn, Vec::new(), Vec::new()),
        };
        // A capture the body moved out of is gone after the call, so the closure is
        // `FnOnce`. A write already made it `FnMut`, and moving out of a capture is
        // the stronger fact.
        if accesses.iter().any(|(local, _)| sub.locals.get(*local as usize).is_some_and(|decl| decl.moved)) {
            kind = CallKind::FnOnce;
        }
        let inner = std::mem::take(&mut sub.inner_closures);
        let sub_created = std::mem::take(&mut sub.created_closures);
        let vars = sub.vars.clone();
        let generic = std::mem::take(&mut sub.generic);
        let locals = std::mem::take(&mut sub.locals);
        drop(sub);
        // What the closure's body settled about the enclosing body's variables is
        // the enclosing body's answer: an argument that unified a generic to a
        // concrete type must be visible where the call is.
        // The same for the open generic arguments, and from the same reason: an
        // argument the closure's own body opened is one the creating body must be
        // able to settle later, and a *new* one it opens afterwards must not be
        // given an index the closure already used.
        for (index, slot) in generic.iter().enumerate() {
            match self.generic.get_mut(index) {
                Some(cell) => {
                    if cell.0.is_none() {
                        cell.0 = slot.0;
                    }
                }
                None => self.generic.push(*slot),
            }
        }
        // The whole index space, not just the prefix it started with: a variable the
        // closure's own body created — the return type nothing declared — is one the
        // creating body must still be able to settle, because `let x: i64 = h();`
        // and `takes_i64(h)` pin it *after* the closure was built.
        for (index, cell) in vars.iter().enumerate() {
            match self.vars.get_mut(index) {
                Some(slot) => {
                    if slot.bound.is_none() {
                        slot.bound = cell.bound;
                    }
                }
                None => self.vars.push(*cell),
            }
        }

        // The closure's body as the item pass sees it: its own def, its own body
        // row, and the environment pointer as its first parameter.
        let body_id = self.store.add_body(busty_store::BodyData { owner: shim, first_hir: 0, end_hir: 0, stmts: 0 });
        let mut checked = CheckedBody {
            closure: Some(id),
            generic: generic.clone(),
            owner: shim,
            body: body_id,
            ty: checked_block.ty,
            sig: FnSig { params: sig.params.clone(), ret: sig.ret },
            locals,
            params: param_ids,
            block: checked_block,
            closures: inner.into_iter().map(|closure| closure.body).collect(),
        };
        // The body is *not* finalised here. Its types are written in the creating
        // body's variable space — `|| n` returns whatever `n` turns out to be — and
        // resolving them now would freeze the fallback width into a type the creator
        // is about to settle. The creating body finalises it once, at its own end.

        // The environment, now that its fields are known: one field per capture,
        // holding either the value or the address of the place it came from. A
        // capture's type is resolved here the way the body's types are, because a
        // capture taken before its variable's type was settled — `let n = 3; |
        // x| x + n` — would otherwise lay the field out as the fallback width.
        // The capture types are left exactly as the body saw them, inference
        // variables included: the creating body has not finished, and a variable it
        // pins later would leave the field at the fallback width. `refresh_captures`
        // at the end of that body settles them.
        let captures = captures;
        register_environment(self.store, self.res, env, &env_name, &captures, span);
        // A closure that captured nothing keeps no environment parameter, which is
        // what makes its shim the same shape as a function pointer. The local was
        // declared first to have an index for a capture to be read through, so it
        // is dropped here with every local id shifted past it.
        if captures.is_empty() {
            drop_local_zero(&mut checked);
        }
        let shim_sig = FnSig {
            params: {
                let mut params = Vec::with_capacity(sig.params.len() + 1);
                if !captures.is_empty() {
                    params.push(env_ptr);
                }
                params.extend(sig.params.iter().copied());
                params
            },
            ret: sig.ret,
        };
        // The body has been checked against this signature; the registered copy is
        // the shim's own, environment parameter first, and the finaliser refreshes it
        // once the creating body has settled.
        match self.res.sigs.get_mut(shim) {
            Some(entry) => *entry = shim_sig,
            None => self.res.sigs.push(shim, shim_sig),
        }
        if let Some(row) = self.store.closures.get_mut(id as usize) {
            row.sig = sig.clone();
            row.kind = kind;
            row.captures = captures.clone();
        }
        for (local, capture) in sources.iter().copied().zip(captures.iter()) {
            if capture.by_ref {
                continue;
            }
            let ty = self.locals.get(local as usize).map(|decl| decl.ty);
            if let Some(ty) = ty.filter(|ty| !self.is_copy_ty(*ty)) {
                let _ = ty;
                if let Some(decl) = self.locals.get_mut(local as usize) {
                    decl.moved = true;
                }
            }
        }
        self.inner_closures.push(PendingClosure {
            body: checked,
            vars: vars.clone(),
            generic: generic.clone(),
        });
        self.created_closures.extend(sub_created);
        Ok(TExpr {
            ty: Ty::Closure(id),
            span,
            kind: TExprKind::Closure { id, captures: sources.iter().map(|local| ClosureInit { local: *local, by_ref: !by_move }).collect() },
        })
    }

    /// The function a path names, when it names one: `helper`, `m::helper`.
    fn function_item_of(&self, segments: &[String]) -> Option<DefId> {
        let def = match segments {
            [name] => self.lookup_value(name)?,
            _ => self.try_value_path(segments, Span::DUMMY)?,
        };
        match self.res.sig(def) {
            // A generic function's address is one instantiation's, and a value has
            // no type arguments to name which: rustc refuses the coercion too.
            Some(_) if !self.res.params(def).is_empty() => None,
            Some(_) => Some(def),
            None => None,
        }
    }

    /// The signature an expression of this type must have to be usable as a
    /// callable: a `fn(..)` type, or a parameter carrying an `Fn(..)` bound.
    fn expected_sig(&self, ty: Ty) -> Option<FnSig> {
        match self.representative(ty) {
            Ty::FnPtr(id) => self.store.fn_ptrs.get(id as usize).cloned(),
            Ty::Param(index) => self
                .res
                .params(self.owner)
                .get(index as usize)
                .and_then(|param| param.call.as_ref())
                .map(|bound| bound.sig.clone()),
            _ => None,
        }
    }

    /// Whether this type is a closure with an empty environment, which is the one
    /// closure that can be a plain function pointer.
    fn captures_nothing(&self, ty: Ty) -> bool {
        match self.representative(ty) {
            Ty::Closure(id) => self.store.closures.get(id as usize).is_some_and(|row| row.captures.is_empty()),
            _ => false,
        }
    }

    /// Whether a value of this type can be used twice: a number, a `bool`, a
    /// reference and a function pointer are copies, a struct or an enum is not, and
    /// a closure is a copy exactly when everything it captured is.
    /// Whether a value of this type owns something a drop releases: a box, or a
    /// struct or enum that is or contains a `Drop` type. The same question codegen
    /// asks of a type's layout, asked here of the registration tables.
    fn owns_a_droppable(&self, ty: Ty) -> bool {
        match self.representative(ty) {
            Ty::Box(_) => true,
            // An object that owns its value releases the allocation behind it
            // through slot 0 of its own table.
            Ty::Dyn { owned: true, .. } => true,
            Ty::Adt(def) => self.adt_owns_a_droppable(def),
            // A tuple owns whatever its elements own, released in declaration
            // order — the same rule a struct's glue follows.
            Ty::Tuple(index) => match self.store.tuple_of(index).map(|elements| elements.to_vec()) {
                Some(elements) => elements.iter().any(|element| self.owns_a_droppable(*element)),
                None => false,
            },
            _ => false,
        }
    }

    fn adt_owns_a_droppable(&self, def: DefId) -> bool {
        if self.res.drop_method(Ty::Adt(def)).is_some() {
            return true;
        }
        // A map owns the block its table lives in, and its only field is a
        // pointer, so a layout walk alone would call it inert: a `let m = c.words;`
        // out of a struct that holds one would copy the block and free it twice.
        if matches!(self.res.builtin_kind(def), Some((busty_store::BuiltinKind::HashMap, _))) {
            return true;
        }
        let Some(layout) = self.res.layout(def) else { return false };
        layout
            .variants
            .iter()
            .any(|variant| variant.fields.iter().any(|field| self.owns_a_droppable(*field)))
    }

    fn is_copy_ty(&self, ty: Ty) -> bool {
        match self.representative(ty) {
            // A box owns an allocation: a copy would free it twice. An object that
            // owns its value is the same box behind two words.
            Ty::Box(_) | Ty::App(_) | Ty::Dyn { owned: true, .. } => false,
            // A struct or an enum is copyable when an `impl Copy` of it exists —
            // the marker a `#[derive(Copy)]` writes.
            Ty::Adt(_) | Ty::App(_) => self.res.is_copy_with(self.store, ty),
            // A tuple is `Copy` exactly when each of its elements is, which is
            // rustc's builtin impl for a tuple of `Copy` types.
            Ty::Tuple(index) => match self.store.tuple_of(index).map(|elements| elements.to_vec()) {
                Some(elements) => elements.iter().all(|element| self.is_copy_ty(*element)),
                None => false,
            },
            // A written capture makes the closure a thing with state: copying it
            // would give two values one environment, so it is moved like a struct.
            Ty::Closure(id) => self
                .store
                .closures
                .get(id as usize)
                .map(|row| {
                    row.captures
                        .iter()
                        .all(|capture| !capture.mutable && (capture.by_ref || self.is_copy_ty(capture.ty)))
                })
                .unwrap_or(false),
            _ => true,
        }
    }

    /// Whether reading a value of `ty` copies it rather than moving it: what a
    /// tuple's element-wise operation and a destructuring `let` both need, written
    /// as one predicate because `is_copy_ty` answers a wider question (a closure
    /// capture's and a `Copy` impl's) and treats an owning type as copyable for
    /// that one.
    fn copies_by_read(&self, ty: Ty) -> bool {
        match self.representative(ty) {
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Unit | Ty::Never => true,
            Ty::Ref { .. } | Ty::PrimRef { .. } | Ty::RawPtr { .. } | Ty::OptRef { .. } => true,
            Ty::Slice { .. } | Ty::Str | Ty::FnPtr(_) | Ty::FnItem(_) => true,
            Ty::Array { elem, .. } | Ty::Option { elem } => self.copies_by_read(elem.ty()),
            Ty::Tuple(index) => match self.store.tuple_of(index).map(|elements| elements.to_vec()) {
                Some(elements) => elements.iter().all(|element| self.copies_by_read(*element)),
                None => false,
            },
            Ty::Adt(def) => self.res.is_copy_with(self.store, Ty::Adt(def)),
            _ => false,
        }
    }

    /// The argument a standard library smart pointer is of, for a type that may
    /// still be an open application inside a body: `Arc<Point>` answers with
    /// `Point`, and every other type with `None`.
    fn smart_pointer_argument(&self, ty: Ty) -> Option<Ty> {
        let (template, args) = match ty {
            Ty::App(app) => {
                let (def, args) = self.res.apps.get(app as usize)?;
                (*def, args.to_vec())
            }
            Ty::Adt(def) => match self.res.instance(def) {
                Some(row) => (row.template, row.args.to_vec()),
                None => (def, Vec::new()),
            },
            _ => return None,
        };
        let smart = self.res.builtins.arc == Some(template) || self.res.builtins.mutex_guard == Some(template);
        match smart {
            true => args.first().copied(),
            false => None,
        }
    }

    /// What a dereference reads, and whether it has to step through a smart
    /// pointer's word first: a `&T` and a captured address are already the address
    /// of the value, while `Arc<T>` and the guard a `Mutex` hands out are one word
    /// holding it.
    fn smart_deref_target(&mut self, ty: Ty, span: Span) -> Result<(bool, Ty), ()> {
        match self.representative(ty) {
            Ty::Ref { def, .. } => Ok((false, Ty::Adt(def))),
            Ty::AppRef { app, .. } => Ok((false, Ty::App(app))),
            // A thin raw pointer dereferences to its element: `&mut *buf_ptr`
            // over a `*mut [MaybeUninit<u8>; N]` cast is the array's place.
            Ty::RawPtr { elem, .. } => Ok((false, elem.ty())),
            Ty::Ptr(pointee) => match self.store.pointees.get(pointee as usize).copied() {
                Some(target) => Ok((false, target)),
                None => {
                    refusal(self.diags, span, "a dereference of an address this build has no type for");
                    Err(())
                }
            },
            Ty::Adt(_) | Ty::App(_) => match self.smart_pointer_argument(ty) {
                Some(target) => Ok((true, target)),
                None => {
                    self.diags.error(
                        Code::CANNOT_DEREF,
                        span,
                        format!(
                            "type `{}` cannot be dereferenced: only a reference and the standard library's smart pointers have a target",
                            self.res.ty_name(ty)
                        ),
                    );
                    Err(())
                }
            },
            other => {
                self.diags.error(
                    Code::CANNOT_DEREF,
                    span,
                    format!("type `{}` cannot be dereferenced", self.res.ty_name(other)),
                );
                Err(())
            }
        }
    }

    /// `Box::new(value)`: one argument, the pointee of the expected type when
    /// there is one, and an error where nothing determines it.
    fn check_box_new(

        &mut self,
        args: &[ExprTree],
        span: Span,
        expected: Option<Ty>,
        callee_span: Span,
    ) -> Result<TExpr, ()> {
        if args.len() != 1 {
            self.diags.error(
                Code::WRONG_ARG_COUNT,
                callee_span,
                format!("this function takes 1 argument but {} were supplied", args.len()),
            );
            return Err(());
        }
        let pointee = match expected.map(|ty| self.representative(ty)) {
            Some(Ty::Box(id)) => self.store.pointee_of(id),
            _ => None,
        };
        let value = self.check_expr(&args[0], pointee)?;
        // A braced struct literal's type is an open application until the body is
        // finalised, so it is materialised here: the box's pointee is a real def
        // with a layout, and a `Ty::App` is neither.
        let ty = self.settle_app(self.representative(value.ty), span);
        let pointee = match (pointee, ty) {
            (Some(pointee), _) => pointee,
            // An unsuffixed literal with nothing to unify against falls back the
            // way rustc's integer and float fallback does.
            (None, Ty::IntVar(_)) => Ty::Int(IntTy::I32),
            (None, Ty::FloatVar(_)) => Ty::Float(busty_store::FloatTy::F64),
            (None, other) => other,
        };
        if matches!(pointee, Ty::Unit | Ty::Never | Ty::IntVar(_) | Ty::FloatVar(_) | Ty::GenVar(_) | Ty::Param(_) | Ty::App(_) | Ty::AppRef { .. }) {
            self.diags.error(
                Code::TYPE_ANNOTATION_NEEDED,
                span,
                "type annotations needed: the type `Box::new` allocates is not determined here",
            );
            return Err(());
        }
        // A zero-sized pointee has no storage to allocate: the written form is
        // refused at registration, and the inferred one (`Box::new(Marker)`) here.
        if let Ty::Adt(def) = pointee {
            if self.res.layout(def).is_some_and(|layout| layout.is_zst()) {
                refusal(self.diags, span, "a `Box` of a zero-sized type");
                return Err(());
            }
        }
        let ty = self.store.intern_box(pointee);
        Ok(TExpr { ty, span, kind: TExprKind::BoxNew(Box::new(value)) })
    }

    /// `Some(value)`: the payload's type is the expected option's, because
    /// nothing else names it — rustc's E0282 where no expectation exists.
    fn check_some(&mut self, args: &[ExprTree], expected: Option<Ty>, span: Span) -> Result<TExpr, ()> {
        // An open generic expectation (`Option::and_then`'s hint, a closure's
        // fresh return slot) is settled by the constructor itself: bind it to
        // the payload's option rather than refusing it as E0282/E0308 — the
        // closure body check reads the binding back as its return type.
        if let Some(open @ (Ty::GenVar(_) | Ty::IntVar(_) | Ty::FloatVar(_))) = expected.map(|ty| self.representative(ty)) {
            if args.len() != 1 {
                self.diags.error(Code::WRONG_ARG_COUNT, span, format!("this function takes 1 argument but {} were supplied", args.len()));
                return Err(());
            }
            // Bind the open generic to an Option of a fresh payload variable,
            // then check the payload against it as the concrete arm does.
            let payload_ty = self.fresh_var(false);
            let payload_var = match payload_ty { Ty::IntVar(i) => i, _ => 0 };
            let _ = self.unify(open, Ty::Option { elem: ElemTy::IntVar(payload_var) });
            let value = self.check_expr(&args[0], Some(payload_ty))?;
            let elem = ElemTy::of(self.representative(value.ty)).unwrap_or(ElemTy::IntVar(payload_var));
            let _ = self.unify(open, Ty::Option { elem });
            return Ok(TExpr { ty: Ty::Option { elem }, span, kind: TExprKind::Some(Box::new(value)) });
        }
        if args.len() != 1 {
            self.diags.error(
                Code::WRONG_ARG_COUNT,
                span,
                format!("this function takes 1 argument but {} were supplied", args.len()),
            );
            return Err(());
        }
        let Some(Ty::Option { elem }) = expected.map(|ty| self.representative(ty)) else {
            match expected.map(|ty| self.representative(ty)) {
                // An expectation that is not an option is a mismatch, which is
                // rustc's E0308 rather than a missing annotation.
                Some(found) => {
                    self.diags.error(
                        Code::TYPE_MISMATCH,
                        span,
                        format!("mismatched types: expected `{}`, found `Option<_>`", self.shown(found)),
                    );
                }
                None => {
                    self.diags.error(
                        Code::TYPE_ANNOTATION_NEEDED,
                        span,
                        "type annotations needed: `Some(…)` takes its payload's type from the place it is used",
                    );
                }
            }
            return Err(());
        };
        let value = self.check_expr(&args[0], Some(elem.ty()))?;
        Ok(TExpr { ty: Ty::Option { elem }, span, kind: TExprKind::Some(Box::new(value)) })
    }

    /// `None`: its payload's type is the expected option's.
    fn check_none(&mut self, expected: Option<Ty>, span: Span) -> Result<TExpr, ()> {
        if let Some(open @ (Ty::GenVar(_) | Ty::IntVar(_) | Ty::FloatVar(_))) = expected.map(|ty| self.representative(ty)) {
            let payload_ty = self.fresh_var(false);
            let payload_var = match payload_ty { Ty::IntVar(i) => i, _ => 0 };
            let elem = ElemTy::IntVar(payload_var);
            let _ = self.unify(open, Ty::Option { elem });
            return Ok(TExpr { ty: Ty::Option { elem }, span, kind: TExprKind::None { elem } });
        }
        let Some(Ty::Option { elem }) = expected.map(|ty| self.representative(ty)) else {
            self.diags.error(
                Code::TYPE_ANNOTATION_NEEDED,
                span,
                "type annotations needed: `None` takes its payload's type from the place it is used",
            );
            return Err(());
        };
        Ok(TExpr { ty: Ty::Option { elem }, span, kind: TExprKind::None { elem } })
    }

    /// One module-level constant's value, at a read site. The initialiser is
    /// checked in the constant's own module, at the type it declared, so a value
    /// the initialiser builds — a generic tuple struct included — is checked here
    /// exactly as it would be if the source were written at the read.
    fn check_const(
        &mut self,
        def: DefId,
        module: ModuleId,
        ty: Ty,
        value: &ExprTree,
        span: Span,
    ) -> Result<TExpr, ()> {
        if self.expanding_consts.contains(&def) || self.failed_consts.contains(&def) {
            // The cycle or the refused initialiser is reported where the
            // constant is first materialised; a read is silence.
            return Err(());
        }
        self.expanding_consts.push(def);
        let outer_module = std::mem::replace(&mut self.module, module);
        let outer_self = self.self_ty.take();
        let outer_in_const = std::mem::replace(&mut self.in_const, true);
        let checked = self.check_expr(value, Some(ty));
        self.in_const = outer_in_const;
        self.module = outer_module;
        self.self_ty = outer_self;
        self.expanding_consts.pop();
        let checked = checked?;
        let ty = self.expect(span, checked.ty, Some(ty))?;
        Ok(TExpr { ty, ..checked })
    }

    /// A constant's initialiser folded to the scalar its declared type names, when
    /// it folds at all: an integer of the declared width, or a `bool`. `None` sends
    /// the read back to the initialiser, which is where a value this build cannot
    /// fold is refused by name.
    fn folded_const(&mut self, ty: Ty, value: &ExprTree, module: ModuleId, span: Span) -> Option<TExpr> {
        match (ty, busty_resolve::const_scalar_value(self.store, self.res, module, value)) {
            (Ty::Int(int), busty_resolve::ScalarFold::Int(value)) if fits_int(int, value) => {
                Some(TExpr { ty, span, kind: TExprKind::Int(value) })
            }
            (Ty::Bool, busty_resolve::ScalarFold::Bool(value)) => Some(TExpr { ty, span, kind: TExprKind::Bool(value) }),
            (Ty::Unit, busty_resolve::ScalarFold::Unit) => Some(TExpr { ty, span, kind: TExprKind::Unit }),
            _ => None,
        }
    }

    /// Materialise one constant by the def the name resolved to. `name` is what
    /// the diagnostic calls it, and what the local is called.
    fn materialize_const(&mut self, def: DefId, name: &str, scope: usize) {
        let Some(item) = self.res.value_item(def) else { return };
        let (module, ty, value, item_span, is_static) = (item.module, item.ty, item.value.clone(), item.span, item.is_static);
        if self.const_locals.iter().any(|(seen, _)| *seen == def) {
            return;
        }
        // Already refused, at the item pass or earlier in this body: the error is
        // reported once.
        if self.failed_consts.contains(&def) {
            return;
        }
        if self.expanding_consts.contains(&def) {
            if !self.const_cycle {
                self.const_cycle = true;
                self.diags.error(
                    Code::UNSUPPORTED,
                    item_span,
                    format!("a constant whose value depends on itself (`{name}`)"),
                );
            }
            return;
        }
        self.expanding_consts.push(def);
        // A constant's initialiser may name another constant of its own module.
        let mut inner = Vec::new();
        collect_path_names(&value, &mut inner);
        inner.sort();
        inner.dedup();
        let outer_module = std::mem::replace(&mut self.module, module);
        for dependency in &inner {
            self.preset_const(dependency, scope, item_span);
        }
        let outer_self = self.self_ty.take();
        let outer_in_const = std::mem::replace(&mut self.in_const, true);
        // A constant whose initialiser folds to a scalar is that value. `size_of`
        // is a call, and rustc evaluates a constant's initialiser at the constant
        // rather than running it at every read; folding it here is what makes
        // `const TAIL: usize = 8 * (size_of::<u64>() < 8) as usize;` readable.
        // A `static` is a place with an address, so its initialiser stays the
        // initialiser; a `const` is the value it declares.
        let folded = if is_static { None } else { self.folded_const(ty, &value, module, item_span) };
        let checked = match folded {
            Some(checked) => Ok(checked),
            None => self.check_expr(&value, Some(ty)),
        };
        self.in_const = outer_in_const;
        self.self_ty = outer_self;
        self.module = outer_module;
        self.expanding_consts.pop();
        let Ok(checked) = checked else {
            self.failed_consts.push(def);
            return;
        };
        // A constant is a value folded at compile time. rustc's E0015 refuses an
        // initialiser that runs code, and this build refuses it by name rather
        // than running a call at the top of every body that reads the value.
        if let Some(what) = not_constant(&checked) {
            self.diags.error(
                Code::UNSUPPORTED,
                item_span,
                format!("constant expression required: `{name}` is initialised with {what}"),
            );
            self.failed_consts.push(def);
            return;
        }
        let local = self.locals.len() as LocalId;
        self.locals.push(LocalDecl {
            name: name.to_owned(),
            ty,
            mutable: false,
            param: false,
            span: item_span,
            scope,
            moved: false,
            init: true,
            assigned: true,
            untyped: false,
        });
        self.const_locals.push((def, local));
        self.preset.push(TStmt::Let { local, init: Some(checked) });
    }

    /// Materialise one module-level constant the body names, its dependencies
    /// first, into a local of the body.
    fn preset_const(&mut self, name: &str, scope: usize, span: Span) {
        // A parameter or a local of the same name is the body's own; a constant
        // behind it is not read here.
        if self.lookup_local(name).is_some() {
            return;
        }
        let Some(def) = self.lookup_value(name) else { return };
        self.materialize_const(def, name, scope);
    }

    /// Materialise a constant the body names by a qualified path
    /// (`tables::TABLE`), so the path is a place as well as a value.
    fn preset_qualified_const(&mut self, segments: &[String], scope: usize, span: Span) {
        if self.qualified_consts.iter().any(|(seen, _)| seen == segments) {
            return;
        }
        let Ok(def) = self.res.item_path(self.store, self.module, segments, false, Namespace::Value, span) else {
            return;
        };
        if self.res.value_item(def).is_none() {
            return;
        }
        // The local is named by the path's own last segment: nothing in the source
        // can collide with it, since a bare name resolves to a local of the body.
        let name = segments.join("::");
        self.materialize_const(def, &name, scope);
        if let Some((_, local)) = self.const_locals.iter().find(|(seen, _)| *seen == def) {
            self.qualified_consts.push((segments.to_vec(), *local));
        }
    }

    fn check_place(&mut self, expr: &ExprTree) -> Result<(TPlace, Ty), ()> {
        if let ExprKind::Path(payload) = &expr.kind {
            let segments = &payload.segments;
            if let Some((_, local)) = self.qualified_consts.iter().find(|(seen, _)| seen == segments) {
                let ty = self.locals[*local as usize].ty;
                return Ok((TPlace { local: *local, projections: Vec::new() }, ty));
            }
        }
        match &expr.kind {
            ExprKind::Path(payload) if payload.segments.len() == 1 => {
                let segments = &payload.segments;
                let local = self.local_of(&segments[0], expr.span)?;
                self.use_place(local, expr.span)?;
                let ty = self.locals[local as usize].ty;
                // A capture is a field of the closure's environment: the place
                // starts at the environment pointer, not at the local.
                match self.capture_of(local) {
                    Some(access) => Ok((self.capture_place(access), ty)),
                    None => Ok((TPlace { local, projections: Vec::new() }, ty)),
                }
            }
            // `*place` as a place: through a box, a reference, an address, or one
            // of the standard library's smart pointers, whose word holds what they
            // point at.
            ExprKind::Unary(UnOp::Deref, inner) => {
                let (mut place, ty) = self.check_place(inner)?;
                let starred = self.representative(ty);
                if let Ty::Box(id) = starred {
                    let Some(pointee) = self.store.pointee_of(id) else {
                        self.diags.error(
                            Code::CANNOT_DEREF,
                            expr.span,
                            "type annotations needed: this dereference names no pointee",
                        );
                        return Err(());
                    };
                    place.projections.push(TProjection::Deref);
                    return Ok((place, pointee));
                }
                // `*w` on a wrapper with a user `Deref`: rustc calls
                // `Deref::deref` and yields a place inside the target, which this
                // build lowers for method calls only.
                if self.smart_pointer_argument(starred).is_none()
                    && self.res.deref_impl(starred, false).is_some()
                {
                    refusal(self.diags, expr.span, "a place use of `*w` through a user `Deref` (`&*w`, `*w = v`)");
                    return Err(());
                }
                let (via_field, target) = self.smart_deref_target(ty, expr.span)?;
                if via_field {
                    place.projections.push(TProjection::Field(0));
                }
                place.projections.push(TProjection::Deref);
                Ok((place, target))
            }
            ExprKind::Field(payload) => {
                let FieldExpr { base, field, field_span } = &**payload;
{
                let (mut place, base_ty) = self.check_place(base)?;
                let mut base_ty = self.representative(base_ty);
                base_ty = match base_ty {
                    Ty::Ref { def, .. } => {
                        place.projections.push(TProjection::Deref);
                        Ty::Adt(def)
                    }
                    Ty::AppRef { app, .. } => {
                        place.projections.push(TProjection::Deref);
                        Ty::App(app)
                    }
                    // `r.0` on a `&(u64, u64)`: a tuple behind a reference reads
                    // through it exactly as a struct behind one does — ryu's
                    // `mul` argument is `&(u64, u64)` and reads `mul.0`/`mul.1`.
                    Ty::RefTo { pointee, .. } => match self.store.pointee_of(pointee) {
                        Some(pointee) => {
                            place.projections.push(TProjection::Deref);
                            pointee
                        }
                        None => base_ty,
                    },
                    // A written `&(u64, u64)` annotation is a `PrimRef` over
                    // the tuple element: the same one-step walk.
                    Ty::PrimRef { elem, .. } => {
                        place.projections.push(TProjection::Deref);
                        elem.ty()
                    }
                    // `b.x` on a boxed struct reads the field on the heap: the box
                    // is dereferenced first.
                    Ty::Box(id) => match self.store.pointee_of(id) {
                        Some(pointee) => {
                            place.projections.push(TProjection::Deref);
                            pointee
                        }
                        None => {
                            self.diags.error(Code::CANNOT_DEREF, expr.span, "type annotations needed: this box names no pointee");
                            return Err(());
                        }
                    },
                    other => other,
                };
                let (llvm, ty) = self.field_of(base_ty, field, *field_span)?;
                place.projections.push(TProjection::Field(llvm));
                Ok((place, ty))
            }
            }
            _ => {
                self.diags.error(
                    Code::NOT_ASSIGNABLE,
                    expr.span,
                    "invalid left-hand side of an assignment",
                );
                Err(())
            }
        }
    }


    /// A place being assigned to: the projections, their type, and the two
    /// mutability rules rustc applies — a frozen binding is E0594 (or E0384 for a
    /// whole binding), and a write through a `&` is E0596.
    fn check_place_target(&mut self, place: &busty_syntax::PlaceTree) -> Result<(TPlace, Ty), ()> {
        let local = self.local_of(&place.base, place.base_span)?;
        // Assigning to the whole binding puts a new value in a moved-out one, which
        // Rust allows; a write *into* a moved value is a use of it, and so is a
        // write through a box or a reference the binding holds.
        if !place.fields.is_empty() || place.derefs > 0 {
            self.use_place(local, place.base_span)?;
        }
        // A capture is written through the closure's environment, so the place
        // starts at the environment pointer. A `&mut` capture is the only kind a
        // closure body may write, and writing one makes the closure `FnMut`.
        let capture = self.capture_of(local);
        if let Some(access) = capture {
            if access.by_ref {
                // A captured variable is writable through the closure when the
                // binding is `mut`, and also when what it holds is a `&mut T` — the
                // same rule a write through a borrow follows outside a closure.
                let through_mut = matches!(self.representative(self.locals[local as usize].ty), Ty::Ref { mutable: true, .. });
                if !self.locals[local as usize].mutable && !through_mut {
                    let written = write_text(place);
                    self.diags.error(
                        Code::ASSIGN_TO_FROZEN,
                        place.span,
                        format!("cannot assign to `{written}`, as it is a captured variable in a closure"),
                    );
                    return Err(());
                }
            }
            if let Some(closure) = self.closure.as_mut() {
                if let Some(row) = closure.captures.get_mut(access.field as usize) {
                    row.mutable = true;
                }
                closure.kind = CallKind::FnMut;
            }
        }
        let base_local = match capture {
            Some(_) => self.closure.as_ref().map(|closure| closure.env_local).unwrap_or(local),
            None => local,
        };
        let mut ty = self.locals[local as usize].ty;
        // Writability follows the projections: a plain binding is writable only
        // if it is `mut`, and a dereference is writable only if it goes through a
        // `&mut` — which is why writing `p.x` needs no `mut p` when `p: &mut T`
        // and does need it when `p: T`.
        let mut writable = self.locals[local as usize].mutable;
        let mut through_shared = false;
        let mut projections = Vec::new();
        // A capture's place is `*env.field`, plus the dereference of the address
        // when the environment holds one.
        if let Some(access) = capture {
            projections.push(TProjection::Deref);
            projections.push(TProjection::Field(access.field));
            if access.by_ref {
                projections.push(TProjection::Deref);
            }
        }
        // A place here is leading stars and then fields, so `*h.b = v` and
        // `(*h).b = v` are one tree: rustc reads the first as `*(h.b)` and the
        // second as a write into the box's pointee's field. The two disagree, and
        // there is no room in this tree to keep them apart, so a place that mixes
        // them is refused by name rather than written into whichever program the
        // walk happens to reach.
        if place.derefs > 0 && !place.fields.is_empty() {
            refusal(
                self.diags,
                place.span,
                "a write through a place that mixes stars and fields (`*h.b = v`)",
            );
            return Err(());
        }
        // The stars the source wrote before the name: `*b = v` writes the value
        // the box owns, a write through `&mut` follows the reference's own
        // mutability rather than the binding's, and a write through a `MutexGuard`
        // is a write through `&mut`.
        for _ in 0..place.derefs {
            match self.representative(ty) {
                Ty::Box(id) => {
                    let Some(pointee) = self.store.pointee_of(id) else {
                        self.diags.error(Code::CANNOT_DEREF, place.span, "type annotations needed: this dereference names no pointee");
                        return Err(());
                    };
                    projections.push(TProjection::Deref);
                    ty = pointee;
                }
                Ty::Ref { def, mutable } => {
                    writable = mutable;
                    through_shared |= !mutable;
                    projections.push(TProjection::Deref);
                    ty = Ty::Adt(def);
                }
                Ty::AppRef { app, mutable } => {
                    writable = mutable;
                    through_shared |= !mutable;
                    projections.push(TProjection::Deref);
                    ty = Ty::App(app);
                }
                Ty::Ptr(pointee) => {
                    match self.store.pointees.get(pointee as usize).copied() {
                        Some(target) => {
                            projections.push(TProjection::Deref);
                            ty = target;
                        }
                        None => {
                            refusal(self.diags, place.span, "a write through an address this build has no type for");
                            return Err(());
                        }
                    }
                }
                Ty::App(_) => {
                    match self.smart_pointer_argument(ty) {
                        Some(target) => {
                            projections.push(TProjection::Field(0));
                            projections.push(TProjection::Deref);
                            ty = target;
                        }
                        None => {
                            refusal(self.diags, place.span, "a write through a value that is not a pointer");
                            return Err(());
                        }
                    }
                }
                Ty::Adt(def) => {
                    let (via_field, target) = match self.res.builtin_kind(def) {
                        Some((busty_store::BuiltinKind::Arc, args)) => {
                            through_shared = true;
                            (true, args.first().copied())
                        }
                        Some((busty_store::BuiltinKind::MutexGuard, args)) => (true, args.first().copied()),
                        _ => {
                            refusal(self.diags, place.span, "a write through a value that is not a pointer");
                            return Err(());
                        }
                    };
                    let Some(target) = target else {
                        refusal(self.diags, place.span, "a write through a smart pointer with no argument");
                        return Err(());
                    };
                    if via_field {
                        projections.push(TProjection::Field(0));
                    }
                    projections.push(TProjection::Deref);
                    ty = target;
                }
                other => {
                    if self.res.deref_impl(other, true).is_some() || self.res.deref_impl(other, false).is_some() {
                        refusal(self.diags, place.span, "a write through a user `Deref`/`DerefMut` (`*w = v`)");
                        return Err(());
                    }
                    self.diags.error(
                        Code::CANNOT_DEREF,
                        place.span,
                        format!("type `{}` cannot be dereferenced", self.shown(other)),
                    );
                    return Err(());
                }
            }
        }
        for field in &place.fields {
            // A dereference is one projection whether the pointee is an
            // instantiation that is still an application or the clone it names.
            match self.representative(ty) {
                Ty::Ref { def, mutable } => {
                    writable = mutable;
                    if !mutable {
                        through_shared = true;
                    }
                    projections.push(TProjection::Deref);
                    ty = Ty::Adt(def);
                }
                Ty::AppRef { app, mutable } => {
                    writable = mutable;
                    if !mutable {
                        through_shared = true;
                    }
                    projections.push(TProjection::Deref);
                    ty = Ty::App(app);
                }
                // A field of a boxed value is a field of the value on the heap:
                // the box itself is walked first.
                Ty::Box(id) => {
                    let Some(pointee) = self.store.pointee_of(id) else {
                        self.diags.error(Code::CANNOT_DEREF, place.span, "type annotations needed: this dereference names no pointee");
                        return Err(());
                    };
                    projections.push(TProjection::Deref);
                    ty = pointee;
                }
                // `r.0` on a `&(u64, u64)` in an assignment place: the tuple
                // behind the reference, read through it as `field_of` does.
                Ty::RefTo { pointee, mutable } => {
                    writable = mutable;
                    if !mutable {
                        through_shared = true;
                    }
                    projections.push(TProjection::Deref);
                    ty = self.store.pointee_of(pointee).unwrap_or(ty);
                }
                // `&(u64, u64)` written in a signature is a `PrimRef` over the
                // tuple element: the same one-word walk `field_of` reads.
                Ty::PrimRef { elem, mutable } => {
                    writable = mutable;
                    if !mutable {
                        through_shared = true;
                    }
                    projections.push(TProjection::Deref);
                    ty = elem.ty();
                }
                _ => {}
            }
            // A tuple field (by position, through a reference or not) is read
            // straight off the tuple row: there is no ADT to decompose.
            let tuple_index = match self.representative(ty) {
                Ty::Tuple(index) => Some(index),
                Ty::RefTo { pointee, .. } => self.store.pointee_of(pointee).map(|pointee| match self.representative(pointee) {
                    Ty::Tuple(index) => index,
                    _ => u32::MAX,
                }),
                _ => None,
            };
            if let Some(index) = tuple_index {
                if index != u32::MAX {
                    let elements = self.store.tuple_of(index).map(|row| row.to_vec()).unwrap_or_default();
                    let (llvm, field_ty) = self.field_of(ty, field, place.span)?;
                    let _ = (elements, llvm);
                    ty = field_ty;
                    projections.push(TProjection::Field(llvm));
                    continue;
                }
            }
            let Some((def, _inst)) = self.decompose(self.representative(ty)) else {
                refusal(self.diags, place.span, "a field read on a type this build cannot decompose");
                return Err(());
            };
            let Some(adt) = self.adt(def) else { return Err(()) };
            let Some(index) = adt.field_index(0, field) else {
                if self.deref_chain(self.representative(ty)).into_iter().any(|target| self.field_reaches(target, field)) {
                    refusal(self.diags, place.span, "a field access through a user `Deref`");
                    return Err(());
                }
                self.diags.error(
                    Code::NO_FIELD,
                    place.span,
                    format!("no field `{}` on type `{}`", field.describe(), adt.name),
                );
                return Err(());
            };
            if !self.field_readable(def, index) {
                self.diags.error(
                    Code::PRIVATE_FIELD,
                    place.span,
                    format!("field `{}` of struct `{}` is private", field.describe(), adt.name),
                );
                return Err(());
            }
            let (llvm, field_ty) = self.field_of(self.representative(ty), field, place.span)?;
            ty = field_ty;
            projections.push(TProjection::Field(llvm));
        }
        let written = write_text(place);
        if through_shared {
            // An assignment, not a borrow: rustc's E0594.
            self.diags.error(
                Code::ASSIGN_TO_FROZEN,
                place.span,
                format!("cannot assign to `{written}`, which is behind a `&` reference"),
            );
            return Err(());
        }
        // A binding that has never held a value is initialized once without
        // `mut` — `let x: i64; x = 1;` is rustc's rule — and the second write to
        // it is the E0384 an initialized binding always gets.
        let first_init =
            place.fields.is_empty() && place.derefs == 0 && capture.is_none() && !self.locals[local as usize].init;
        if !writable && !first_init {
            // rustc's two wordings: a parameter is an argument, every other
            // binding has already been initialised by its `let`; a place inside
            // any binding is E0594, a whole binding E0384.
            let message = match (self.locals[local as usize].param, place.fields.is_empty()) {
                (true, true) => format!("cannot assign to immutable argument `{}`", place.base),
                (false, true) => format!("cannot assign twice to immutable variable `{}`", place.base),
                _ => format!("cannot assign to `{written}`, as `{}` is not declared as mutable", place.base),
            };
            let code = match place.fields.is_empty() {
                true => Code::ASSIGN_TO_IMMUTABLE,
                false => Code::ASSIGN_TO_FROZEN,
            };
            self.diags.error(code, place.span, message);
            return Err(());
        }
        Ok((TPlace { local: base_local, projections }, ty))
    }

    /// `&mut place`: the same two mutability rules, with the borrow's own wording.
    fn check_place_can_write(&mut self, place: &TPlace, span: Span, writing: bool) -> Result<(), ()> {
        let local = &self.locals[place.local as usize];
        // Writability follows the projections the place walks, exactly as
        // `check_place_target` follows them for an assignment: a plain binding is
        // writable only when it is `mut`, and a step through a reference is
        // writable only when the reference is `&mut`. Reading it as one rule over
        // the chain is what keeps a `&` behind a field, or behind a pointee that is
        // still an open instantiation, from being writable.
        let mut ty = local.ty;
        let mut writable = local.mutable;
        let mut through_shared = false;
        // A write through an index is a write through the place's own type: behind
        // a `&mut [T]` it is allowed, and behind a `&[T]` it is rustc's "cannot
        // assign to … which is behind a `&` reference".
        match self.representative(ty) {
            Ty::Slice { mutable, .. } => {
                writable = mutable;
                through_shared = !mutable;
            }
            _ => {}
        }
        for projection in &place.projections {
            match projection {
                TProjection::Deref => match self.representative(ty) {
                    Ty::Ref { def, mutable } => {
                        writable = mutable;
                        through_shared |= !mutable;
                        ty = Ty::Adt(def);
                    }
                    Ty::AppRef { app, mutable } => {
                        writable = mutable;
                        through_shared |= !mutable;
                        ty = Ty::App(app);
                    }
                    // A box's own mutability is its binding's: `let mut b` is what
                    // makes `&mut *b` legal, exactly as rustc has it.
                    Ty::Box(id) => {
                        if let Some(pointee) = self.store.pointee_of(id) {
                            ty = pointee;
                        }
                    }
                    // A reference to a container writes what a reference writes:
                    // `out: &mut Vec<T>` makes `(*out).push(..)` a write through a
                    // `&mut`, and `out: &Vec<T>` is E0596, as rustc has it.
                    Ty::RefTo { pointee, mutable } => {
                        writable = mutable;
                        through_shared |= !mutable;
                        if let Some(pointee) = self.store.pointee_of(pointee) {
                            ty = pointee;
                        }
                    }
                    // Through a raw pointer the pointer's own mutability is the
                    // authority, not the binding's: `&mut *p` over a `*mut T`
                    // binding that was never declared `mut` is rustc's own
                    // shape (`itoa`'s buffer write). A pointee-carried pointer
                    // (`*const [T; N]` by cast) is writable the same way.
                    Ty::RawPtr { elem, mutable } => {
                        writable = mutable;
                        through_shared |= !mutable;
                        ty = elem.ty();
                    }
                    Ty::Ptr(pointee) => {
                        writable = true;
                        if let Some(pointee) = self.store.pointees.get(pointee as usize).copied() {
                            ty = pointee;
                        }
                    }
                    _ => {}
                },
                TProjection::Field(index) => {
                    if let Ty::App(id) = self.representative(ty) {
                        if let Some((def, args)) = self.res.apps.get(id as usize).map(|(d, a)| (*d, a.to_vec())) {
                            let args: Vec<Ty> = args.iter().map(|arg| self.representative(*arg)).collect();
                            if let Some(clone) = self.res.instantiate(self.store, def, &args) {
                                ty = Ty::Adt(clone);
                            }
                        }
                    }
                    let next = match self.representative(ty) {
                        Ty::Adt(def) => self.res.layout(def).and_then(|layout| layout.field_ty(*index)),
                        _ => None,
                    };
                    if let Some(next) = next {
                        ty = next;
                        if let Ty::Slice { mutable, .. } = self.representative(ty) {
                            writable = mutable;
                            through_shared |= !mutable;
                        }
                    }
                }
            }
        }
        if through_shared {
            // An assignment behind a `&` is rustc's E0594 and a `&mut` borrow of
            // one is its E0596: the two codes name the two different things the
            // program asked for.
            let (code, message) = match writing {
                true => (
                    Code::ASSIGN_TO_FROZEN,
                    format!("cannot assign to `{}`, which is behind a `&` reference", local.name),
                ),
                false => (
                    Code::BORROW_AS_MUTABLE,
                    format!("cannot borrow `{}` as mutable, as it is behind a `&` reference", local.name),
                ),
            };
            self.diags.error(code, span, message);
            return Err(());
        }
        // A vector a live `for` loop is reading through a slice of its buffer
        // cannot be written: growing it moves the buffer the loop is walking, which
        // is rustc's E0502 and a read of freed memory here. The mutability codes
        // come first, because a binding that is not `mut` is E0596 whatever it is
        // being read for — rustc reports the same.
        if self.frozen.iter().any(|frozen| frozen.local == place.local && frozen.projections == place.projections) {
            let name = self.locals[place.local as usize].name.clone();
            self.diags.error(
                Code::BORROW_CONFLICT,
                span,
                format!("cannot borrow `{name}` as mutable because it is also borrowed as immutable"),
            );
            return Err(());
        }
        // A borrow is E0596 and an assignment is E0594, as rustc splits them.
        if !writable {
            let message = match writing {
                true => format!("cannot assign to `{}`, as it is not declared as mutable", local.name),
                false => format!("cannot borrow `{}` as mutable, as it is not declared as mutable", local.name),
            };
            let code = match writing {
                true => Code::ASSIGN_TO_FROZEN,
                false => Code::BORROW_AS_MUTABLE,
            };
            self.diags.error(code, span, message);
            return Err(());
        }
        Ok(())
    }

    /// `match scrutinee { … }`: one pattern per arm, one type for every body, and
    /// a check that the arms cover every value the scrutinee can have.
    fn check_match(
        &mut self,
        scrutinee: &ExprTree,
        arms: &[ArmTree],
        span: Span,
        expected: Option<Ty>,
    ) -> Result<(Ty, TExprKind), ()> {
        let scrutinee = self.check_expr(scrutinee, None)?;
        // A `match self` inside an `&self` method reads through the reference:
        // rustc's default binding mode derefs a reference scrutinee, so the
        // patterns see the type behind it and a scalar payload still copies.
        let whole_ty = self.representative(scrutinee.ty);
        // A reference scrutinee is read through, whether it points at the clone an
        // instantiation names or at the template an open application is: the
        // patterns match the variants of the declaration either way.
        let (scrutinee_ty, deref) = match self.pattern_pointee(whole_ty) {
            Some(pointee) => (pointee, true),
            None => (whole_ty, false),
        };
        if arms.is_empty() {
            // A type with no values has nothing to cover: `match x {}` over an
            // uninhabited enum is exhaustive and diverges.
            let uninhabited = match scrutinee_ty {
                Ty::Adt(def) => self.res.adt(def).is_some_and(|adt| adt.variants.is_empty()),
                _ => false,
            };
            if uninhabited {
                return Ok((Ty::Never, TExprKind::Match { scrutinee: Box::new(scrutinee), arms: Vec::new() }));
            }
            self.diags.error(Code::NON_EXHAUSTIVE_MATCH, span, "non-exhaustive patterns: `_` not covered");
            return Err(());
        }
        // The scrutinee is read once, into a local, and every arm reads its
        // bindings out of that one place: a `match` moves its scrutinee, so
        // re-evaluating it per arm would run side effects once per arm.
        let scrutinee_local = self.locals.len() as LocalId;
        self.locals.push(LocalDecl {
            name: "<scrutinee>".to_owned(),
            ty: scrutinee_ty,
            mutable: false,
            param: false,
            span,
            scope: *self.scopes.last().unwrap_or(&0),
            moved: false,
            init: true,
            assigned: true,
            untyped: false,
        });

        // Reading the scrutinee moved it if it named a place. Matching binds
        // *fields* out of it, and binding a field of a scalar type copies instead
        // of moving, so an arm that binds nothing movable leaves the place usable:
        // `match s { Step::Done => break, _ => {} }` does not consume `s` (rustc
        // allows the next iteration to read it again). The arm that does bind a
        // whole value still moves the scrutinee.
        let scrutinee_place = match &scrutinee.kind {
            TExprKind::Local(local) => Some(*local),
            TExprKind::Read { place } => Some(place.local),
            // `match *b`: the box is the place an arm that binds only a `Copy`
            // payload leaves usable.
            TExprKind::BoxTake { place } => Some(place.local),
            _ => None,
        };
        let mut moved_by_an_arm = false;
        // `match &arr`: the borrow carries the array's length even though its
        // type is a slice, so an arm's length test can be decided here.
        let known_len = match (&scrutinee.kind, scrutinee_ty) {
            (TExprKind::MakeSlice { place, .. }, Ty::Slice { .. }) => {
                match self.place_ty(place).map(|ty| self.representative(ty)) {
                    Some(Ty::Array { len, .. }) => Some(len),
                    _ => None,
                }
            }
            _ => None,
        };

        let mut covered: Vec<Cover> = Vec::new();
        let mut checked_arms = Vec::with_capacity(arms.len());
        let mut result_ty: Option<Ty> = None;
        let before_arms = self.move_flags();
        let before_inits = self.init_flags();
        let mut arm_moves: Vec<Vec<bool>> = Vec::with_capacity(arms.len());
        let mut arm_inits: Vec<Vec<bool>> = Vec::with_capacity(arms.len());
        for arm in arms {
            self.restore_move_flags(&before_arms);
            self.restore_init_flags(&before_inits);
            let scope = self.next_scope;
            self.next_scope += 1;
            self.scopes.push(scope);
            let pattern = match self.check_pattern(
                &arm.pattern,
                scrutinee_ty,
                whole_ty,
                scrutinee_local,
                deref,
                known_len,
            ) {
                Ok(pattern) => pattern,
                Err(()) => {
                    self.scopes.pop();
                    return Err(());
                }
            };
            if self.check_pattern_bindings_unique(&pattern).is_err() {
                self.scopes.pop();
                return Err(());
            }
            self.note_cover(&mut covered, &pattern);
            // The arm's body sees the scrutinee whether or not this pattern moved
            // something out of it.
            if !self.pattern_moves(&pattern) {
                if let Some(local) = scrutinee_place {
                    self.locals[local as usize].moved = false;
                }
            }
            let body = match self.check_expr(&arm.body, expected.or(result_ty)) {
                Ok(body) => body,
                Err(()) => {
                    self.scopes.pop();
                    return Err(());
                }
            };
            self.scopes.pop();
            let body_ty = self.representative(body.ty);
            let completes = !self.expr_diverges(&body);
            result_ty = Some(match result_ty {
                None => body_ty,
                Some(previous) if matches!(previous, Ty::Never) => body_ty,
                Some(previous) if matches!(body_ty, Ty::Never) => previous,
                Some(previous) => match self.unify(previous, body_ty) {
                    Some(ty) => ty,
                    None => {
                        self.diags.error(
                            Code::TYPE_MISMATCH,
                            arm.span,
                            format!(
                                "`match` arms have incompatible types: expected `{}`, found `{}`",
                                self.shown(previous),
                                self.shown(body_ty)
                            ),
                        );
                        return Err(());
                    }
                },
            });
            moved_by_an_arm |= self.pattern_moves(&pattern);
            checked_arms.push(TArm { pattern, body });
            if completes {
                arm_moves.push(self.move_flags());
                arm_inits.push(self.init_flags());
            }
        }
        // After the match, a local is moved when *every arm that can reach the
        // join* left it moved — the arms' own flags, OR'd together. Restoring the
        // pre-match baseline first would keep the scrutinee's own move (which an
        // arm may have undone by reassigning it) in the result.
        match arm_moves.split_first() {
            Some((first, rest)) => {
                self.restore_move_flags(first);
                for flags in rest {
                    self.merge_move_flags(flags);
                }
            }
            None => self.restore_move_flags(&before_arms),
        }
        // Initialization joins every arm that reaches the join, the same way and
        // the other way round: initialized after the `match` only when every arm
        // that completes initialized it.
        match arm_inits.split_first() {
            Some((first, rest)) => {
                self.restore_init_flags(first);
                for flags in rest {
                    self.merge_init_flags(flags);
                }
            }
            None => self.restore_init_flags(&before_inits),
        }
        if !moved_by_an_arm {
            if let Some(local) = scrutinee_place {
                self.locals[local as usize].moved = false;
            }
        }
        // A `match *b` whose arms bind only `Copy` payloads copies out of the box,
        // so the box keeps its value and must not be released: the scrutinee is a
        // read, not the move a `let v = *b;` is.
        let mut scrutinee = scrutinee;
        if !moved_by_an_arm {
            if let TExprKind::BoxTake { place } = &scrutinee.kind {
                scrutinee.kind = TExprKind::Read { place: place.clone() };
            }
        }
        self.check_exhaustive(&covered, scrutinee_ty, span)?;
        // A `match` whose arms all diverge is `!`, like an `if` whose arms do.
        let ty = match arm_moves.first() {
            Some(_) => result_ty.unwrap_or(Ty::Unit),
            None => Ty::Never,
        };
        Ok((ty, TExprKind::Match { scrutinee: Box::new(scrutinee), arms: checked_arms }))
    }

    /// Whether binding this pattern moves anything out of the scrutinee. A scalar
    /// is copied into the binding; a struct or enum value is moved.
    fn pattern_moves(&self, pattern: &TPat) -> bool {
        match pattern {
            TPat::Wild => false,
            TPat::Bind(local) => !self.is_copy(*local),
            TPat::Bool(_) | TPat::Int { .. } => false,
            TPat::Variant { bindings, .. } => bindings.iter().any(|(_, local, _)| !self.is_copy(*local)),
            // A slice pattern's elements are scalars (anything else is refused
            // above), so binding one copies instead of moving.
            TPat::Slice { .. } => false,
            TPat::OptionSome(local) => !self.is_copy(*local),
            TPat::OptionTuple { elements, .. } => elements.iter().any(|local| !self.is_copy(*local)),
            TPat::OptionNone => false,
        }
    }

    fn is_copy(&self, local: LocalId) -> bool {
        match self.representative(self.locals[local as usize].ty) {
            Ty::Int(_)
        | Ty::Float(_)
        | Ty::Bool
        | Ty::Char
        // `&str` is a pointer and a length: copying it copies the pair.
        | Ty::Str
        | Ty::Ref { .. }
        | Ty::AppRef { .. }
        | Ty::PrimRef { .. }
        | Ty::RefTo { .. }
        | Ty::GenRef { .. } => true,
            // A slice is a pointer and a length: copying it copies the pair.
            Ty::Slice { .. } => true,
            // An array of scalars is `Copy`, as rustc's `[i32; N]` is. An array of
            // a struct moves with the struct, which is this build's rule for one.
            Ty::Array { elem, .. } => !matches!(elem, ElemTy::Adt(_)),
            _ => false,
        }
    }

    fn is_scalar(&self, ty: Ty) -> bool {
        matches!(self.representative(ty), Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char)
    }

    /// Whether a payload of this type is copied into a pattern binding, which is
    /// what rustc does for a `Copy` type read through a reference: a scalar, a
    /// frozen pair (`&str`, `&T`, a slice), a tuple or array of copied elements,
    /// or an ADT with a `Copy` impl. Anything else — a `String`, a `Vec`, a
    /// `Box`, a struct without `Copy` — is bound by reference instead, by
    /// [`pattern_binding_ty`](Self::pattern_binding_ty).
    fn payload_copyable(&self, ty: Ty) -> bool {
        match self.representative(ty) {
            Ty::Int(_)
            | Ty::Float(_)
            | Ty::Bool
            | Ty::Char
            | Ty::Str
            | Ty::Ref { .. }
            | Ty::AppRef { .. }
            | Ty::PrimRef { .. }
            | Ty::RefTo { .. }
            | Ty::GenRef { .. }
            | Ty::Slice { .. }
            | Ty::RawPtr { .. }
            | Ty::Ptr(_) => true,
            Ty::Tuple(index) => match self.store.tuple_of(index).map(|elements| elements.to_vec()) {
                Some(elements) => elements.iter().all(|element| self.payload_copyable(*element)),
                None => false,
            },
            Ty::Array { elem, .. } => self.payload_copyable(elem.ty()),
            Ty::Adt(_) | Ty::App(_) => self.res.is_copy_with(self.store, ty),
            _ => false,
        }
    }

    /// The type a pattern binding for one payload gets, and whether MIR fills it
    /// with the payload's address (`true`) rather than a copy of the payload.
    /// Through a reference (`deref`), a payload this build does not copy binds
    /// as `&payload` — rustc's default binding mode — in the one-word reference
    /// shapes a borrow already takes; a payload with no such shape (a `String`,
    /// a `Vec`, a fat `&[T; N]`) keeps the refusal by name. Off a reference, and
    /// for every copied type, the binding is the payload by value, as before.
    fn pattern_binding_ty(&mut self, ty: Ty, deref: bool, span: Span) -> Option<(Ty, bool)> {
        if !deref || self.payload_copyable(ty) {
            return Some((ty, false));
        }
        let borrowed = match self.representative(ty) {
            Ty::Adt(def) => Ty::Ref { def, mutable: false },
            Ty::App(app) => Ty::AppRef { app, mutable: false },
            Ty::Option { .. } => Ty::RefTo { pointee: self.store.intern_pointee(ty), mutable: false },
            other => match ElemTy::of(other) {
                Some(elem) if !elem.is_open() => Ty::PrimRef { elem, mutable: false },
                _ => Ty::Unit,
            },
        };
        match borrowed {
            Ty::Unit => {
                refusal(self.diags, span, "a payload bound through a reference");
                None
            }
            borrowed => Some((borrowed, true)),
        }
    }

    fn note_cover(&self, covered: &mut Vec<Cover>, pattern: &TPat) {
        match pattern {
            TPat::Wild | TPat::Bind(_) => covered.push(Cover::All),
            TPat::Variant { tagged: false, .. } => covered.push(Cover::All),
            TPat::Variant { variant, .. } => covered.push(Cover::Variant(*variant)),
            TPat::OptionSome(_) | TPat::OptionTuple { .. } => covered.push(Cover::Variant(0)),
            TPat::OptionNone => covered.push(Cover::Variant(1)),
            // A slice pattern covers everything only when its type fixes the
            // length and the pattern names every element possible — an array with
            // a rest — or when it asks for no particular length (`[..]`, which is
            // `AtLeast(0)`). Any other arm covers one length and never all of them.
            TPat::Slice { test: SliceTest::Always, .. } | TPat::Slice { test: SliceTest::AtLeast(0), .. } => {
                covered.push(Cover::All)
            }
            TPat::Slice { .. } => {}
            TPat::Bool(value) => covered.push(Cover::Bool(*value)),
            // A tuple pattern binds every element, so it matches every value of
            // its type. A tuple pattern holding a literal in a slot is refused by
            // name below, which is what keeps this true.
            // An integer literal on an integer scrutinee covers one value, and
            // this build cannot enumerate an integer's range: the `_` arm is what
            // makes such a match exhaustive.
            TPat::Int { .. } => {}
        }
    }

    /// Every arm's pattern against the scrutinee's type; bindings become locals.
    /// One pattern against the scrutinee. `scrutinee_ty` is the type the pattern
    /// sees — behind a reference when `deref` is set, which is rustc's default
    /// binding mode for `match self` inside an `&self` method — and `whole_ty` is
    /// the type of the value itself, which is what a whole-scrutinee binding binds.
    fn check_pattern(
        &mut self,
        pattern: &PatTree,
        scrutinee_ty: Ty,
        whole_ty: Ty,
        scrutinee_local: LocalId,
        deref: bool,
        known_len: Option<u64>,
    ) -> Result<TPat, ()> {
        match pattern {
            PatTree::Wild => Ok(TPat::Wild),
            PatTree::Unsupported { what, span } => {
                refusal(self.diags, *span, what);
                Err(())
            }
            PatTree::Binding { name, mutable, span } => {
                // `None` against this build's `Option` names its empty tag: the
                // parser reads a bare path as a binding, and rustc's answer is a
                // pattern rather than a shadowing binding.
                if name == "None" && matches!(self.representative(scrutinee_ty), Ty::Option { .. }) && !*mutable {
                    return Ok(TPat::OptionNone);
                }
                // A binding named the same as a variant of the matched type covers
                // every value and swallows the arms after it, which is a program
                // that reads as a match and does not match: rustc refuses it with
                // E0170 rather than let the arm always take.
                if let Ty::Adt(def) = self.representative(scrutinee_ty) {
                    if self.variant_of(def, name).is_some() {
                        self.diags.error(
                            Code::PATTERN_SHADOWS_VARIANT,
                            *span,
                            format!(
                                "pattern binding `{name}` is named the same as one of the variants of the type `{}`",
                                self.res.adt_name(def).unwrap_or("this type")
                            ),
                        );
                        return Err(());
                    }
                }
                // A bare name that is a unit struct is that value, not a binding:
                // against the unit struct it names it covers everything the
                // scrutinee can be, and against any other type it is a mismatch.
                // A tuple struct holds the same name in the value namespace, so a
                // binding may not take it (rustc's E0530); an enum and a
                // named-field struct keep no value name and a binding with that
                // name is just a binding.
                if let Some(named) = self.lookup_type(name) {
                    let adt = self.res.adt(named);
                    // Only a tuple struct holds its name in the value namespace
                    // (`struct P;` and an enum are types alone, and a binding may
                    // take their name), which is what rustc's E0530 is about.
                    let tuple_struct = adt.as_ref().is_some_and(|adt| adt.kind == AdtKind::Struct && adt.variants[0].tuple);
                    if tuple_struct {
                        self.diags.error(
                            Code::SHADOWED_STRUCT,
                            *span,
                            format!("match bindings cannot shadow tuple structs: `{name}` already names one"),
                        );
                        return Err(());
                    }
                    let unit_struct = adt.as_ref().is_some_and(|adt| {
                        adt.kind == AdtKind::Struct && !adt.variants[0].tuple && adt.variants[0].fields.is_empty()
                    });
                    if unit_struct {
                        if matches!(self.representative(scrutinee_ty), Ty::Adt(def) if def == named) {
                            return Ok(TPat::Wild);
                        }
                        self.diags.error(
                            Code::TYPE_MISMATCH,
                            *span,
                            format!(
                                "mismatched types: `{name}` is interpreted as a unit struct, not a new binding"
                            ),
                        );
                        return Err(());
                    }
                }
                self.locals.push(LocalDecl {
                    name: name.clone(),
                    ty: whole_ty,
                    mutable: *mutable,
                    param: false,
                    span: *span,
                    scope: *self.scopes.last().unwrap_or(&0),
                    moved: false,
                    init: true,
                    assigned: true,
                    untyped: false,
                });
                let local = (self.locals.len() - 1) as LocalId;
                // A binding of the whole scrutinee is a copy of it, and it covers
                // everything the scrutinee could be.
                Ok(TPat::Bind(local))
            }
            PatTree::Literal(literal) => match (&literal.kind, scrutinee_ty) {
                // The scrutinee is still an inference variable: an unsuffixed
                // literal pattern leaves it open, the way rustc does, so
                // `let n = 3; match n { 0 => .. }` and a later `take(n)` taking an
                // `i64` both hold. The range check waits for the type to resolve.
                (ExprKind::Int { value, .. }, Ty::IntVar(_)) => Ok(TPat::Int { value: value.get(), span: literal.span }),
                (ExprKind::Int { value, .. }, Ty::Int(int)) => {
                    let value = value.get();
                    if value < int.min() || value > int.max() {
                        self.diags.error(
                            Code::LITERAL_OUT_OF_RANGE,
                            literal.span,
                            format!("literal out of range for `{}`: {value}", int.name()),
                        );
                        return Err(());
                    }
                    Ok(TPat::Int { value, span: literal.span })
                }
                (ExprKind::Bool(value), Ty::Bool) => Ok(TPat::Bool(*value)),
                // rustc words a literal pattern against the wrong type as a
                // mismatch on the pattern: "found integer" is its own spelling for
                // an unsuffixed literal.
                (ExprKind::Int { .. }, ty) => {
                    self.diags.error(
                        Code::TYPE_MISMATCH,
                        literal.span,
                        format!("mismatched types: expected `{}`, found integer", self.shown(ty)),
                    );
                    Err(())
                }
                (ExprKind::Bool(_), ty) => {
                    self.diags.error(
                        Code::TYPE_MISMATCH,
                        literal.span,
                        format!("mismatched types: expected `{}`, found `bool`", self.shown(ty)),
                    );
                    Err(())
                }
                (_, ty) => {
                    refusal(self.diags, literal.span, &format!("a literal pattern against `{}`", self.shown(ty)));
                    Err(())
                }
            },
            PatTree::Variant { path, path_span, args, parens } => {
                let name = path.last().cloned().unwrap_or_default();
                // `Some(x)` and `None` against this build's own `Option`: a tag
                // and a payload, not an `Adt`, so the variant machinery below does
                // not describe them.
                // `Option<&T>` matches the same way: the payload binds as the
                // reference the option carries.
                let scrutinee_elem = match self.representative(scrutinee_ty) {
                    Ty::Option { elem } => Some(elem),
                    Ty::OptRef { elem, .. } => Some(elem),
                    _ => None,
                };
                if let Some(elem) = scrutinee_elem {
                    let qualified = path.len() > 1;
                    let wants_some = name == "Some" && *parens;
                    let wants_none = name == "None" && !*parens;
                    if !(wants_some || wants_none) {
                        self.diags.error(
                            Code::TYPE_MISMATCH,
                            *path_span,
                            format!(
                                "mismatched types: expected `{}`, found a variant pattern",
                                self.shown(scrutinee_ty)
                            ),
                        );
                        return Err(());
                    }
                    let _ = qualified;
                    if wants_some {
                        if args.len() != 1 {
                            self.diags.error(
                                Code::PATTERN_FIELD_COUNT,
                                *path_span,
                                "this pattern has 1 field, but the corresponding tuple variant has 1 field".to_owned(),
                            );
                            return Err(());
                        }
                        let payload = match self.representative(scrutinee_ty) {
                            Ty::OptRef { mutable, .. } => match elem {
                                ElemTy::Adt(def) => Ty::Ref { def, mutable },
                                other => Ty::PrimRef { elem: other, mutable },
                            },
                            _ => elem.ty(),
                        };
                        let mut projections = Vec::new();
                        if deref {
                            projections.push(TProjection::Deref);
                        }
                        projections.push(TProjection::Field(1));
                        let place = TPlace { local: scrutinee_local, projections };
                        let local = match &args[0] {
                            PatTree::Wild => {
                                // `Some(_)` binds nothing, and rustc has no local
                                // for a `_`: a nameless one holds the payload so the
                                // arm's shape stays uniform.
                                self.locals.push(LocalDecl {
                                    name: String::new(),
                                    ty: payload,
                                    mutable: false,
                                    param: false,
                                    span: *path_span,
                                    scope: *self.scopes.last().unwrap_or(&0),
                                    moved: false,
                                    init: true,
                                    assigned: true,
                                    untyped: false,
                                });
                                (self.locals.len() - 1) as LocalId
                            }
                            PatTree::Binding { name, mutable, span } => {
                                self.locals.push(LocalDecl {
                                    name: name.clone(),
                                    ty: payload,
                                    mutable: *mutable,
                                    param: false,
                                    span: *span,
                                    scope: *self.scopes.last().unwrap_or(&0),
                                    moved: false,
                                    init: true,
                                    assigned: true,
                                    untyped: false,
                                });
                                (self.locals.len() - 1) as LocalId
                            }
                            PatTree::Tuple { elems, span: tuple_span } => {
                                // `Some((a, b))`: the payload local holds the
                                // tuple itself (nameless, like `Some(_)`), and
                                // each element binds its own local, read out
                                // of it when the arm runs. The payload's own
                                // `deref` (a `&(a, b)` the front end folded to
                                // the tuple) reads through the same local: the
                                // payload was copied out of the option, so its
                                // fields are values either way.
                                let Ty::Tuple(tuple_index) = self.representative(payload) else {
                                    refusal(self.diags, *tuple_span, "a tuple pattern against a non-tuple `Some` payload");
                                    return Err(());
                                };
                                let members = self.store.tuple_of(tuple_index).map(|row| row.to_vec()).unwrap_or_default();
                                if members.len() != elems.len() {
                                    self.diags.error(
                                        Code::PATTERN_FIELD_COUNT,
                                        *tuple_span,
                                        format!(
                                            "this pattern has {} elements, but the corresponding tuple has {} elements",
                                            elems.len(),
                                            members.len()
                                        ),
                                    );
                                    return Err(());
                                }
                                let payload_local = {
                                    self.locals.push(LocalDecl {
                                        name: String::new(),
                                        ty: payload,
                                        mutable: false,
                                        param: false,
                                        span: *path_span,
                                        scope: *self.scopes.last().unwrap_or(&0),
                                        moved: false,
                                        init: true,
                                        assigned: true,
                                        untyped: false,
                                    });
                                    (self.locals.len() - 1) as LocalId
                                };
                                let mut elements: Vec<LocalId> = Vec::with_capacity(elems.len());
                                for (elem_pat, member_ty) in elems.iter().zip(members.iter()) {
                                    let elem_local = match elem_pat {
                                        PatTree::Wild => {
                                            self.locals.push(LocalDecl {
                                                name: String::new(),
                                                ty: *member_ty,
                                                mutable: false,
                                                param: false,
                                                span: *tuple_span,
                                                scope: *self.scopes.last().unwrap_or(&0),
                                                moved: false,
                                                init: true,
                                                assigned: true,
                                                untyped: false,
                                            });
                                            (self.locals.len() - 1) as LocalId
                                        }
                                        PatTree::Binding { name, mutable, span } => {
                                            self.locals.push(LocalDecl {
                                                name: name.clone(),
                                                ty: *member_ty,
                                                mutable: *mutable,
                                                param: false,
                                                span: *span,
                                                scope: *self.scopes.last().unwrap_or(&0),
                                                moved: false,
                                                init: true,
                                                assigned: true,
                                                untyped: false,
                                            });
                                            (self.locals.len() - 1) as LocalId
                                        }
                                        other => {
                                            let (what, span) = match other {
                                                PatTree::Unsupported { what, span } => (what.clone(), *span),
                                                _ => ("a nested pattern".to_owned(), *path_span),
                                            };
                                            refusal(self.diags, span, &what);
                                            return Err(());
                                        }
                                    };
                                    elements.push(elem_local);
                                }
                                let _ = place;
                                return Ok(TPat::OptionTuple { payload: payload_local, elements });
                            }
                            other => {
                                let (what, span) = match other {
                                    PatTree::Unsupported { what, span } => (what.clone(), *span),
                                    _ => ("a nested pattern".to_owned(), *path_span),
                                };
                                refusal(self.diags, span, &what);
                                return Err(());
                            }
                        };
                        let _ = place;
                        return Ok(TPat::OptionSome(local));
                    }
                    return Ok(TPat::OptionNone);
                }
                let decomposed = self.decompose(scrutinee_ty);
                let Some((def, inst)) = decomposed else {
                    // A variant path against a value that is not an enum: rustc
                    // reads the path as naming the enum and reports the mismatch —
                    // unless the path names nothing, in which case that is the error
                    // it reports first.
                    let qualifier = &path[..path.len().saturating_sub(1)];
                    if !qualifier.is_empty() {
                        // What the qualifier names decides the code: a module with no
                        // such constant is E0531, a type with no such associated item
                        // is E0599, and a name that resolves to nothing is E0433 —
                        // before the scrutinee's type is even considered.
                        if let Ok(module) = self.res.module_path(self.store, self.module, qualifier, false, *path_span)
                        {
                            self.diags.error(
                                Code::NO_CONSTANT_PATTERN,
                                *path_span,
                                format!(
                                    "cannot find unit struct, unit variant or constant `{name}` in module `{}`",
                                    self.res.module_name(module)
                                ),
                            );
                            return Err(());
                        }
                        if self.try_type_path(qualifier, *path_span).is_some() {
                            self.diags.error(
                                Code::NO_METHOD,
                                *path_span,
                                format!("no associated function or constant named `{name}` found for this type"),
                            );
                            return Err(());
                        }
                        if let Err(error) =
                            self.res.item_path(self.store, self.module, qualifier, false, Namespace::Type, *path_span)
                        {
                            if error.code != Code::TYPE_NOT_FOUND {
                                self.diags.error(error.code, *path_span, error.message);
                                return Err(());
                            }
                        }
                        self.diags.error(
                            Code::RESOLVE_FAILED,
                            *path_span,
                            format!("cannot find module or crate `{}` in this scope", qualifier.join("::")),
                        );
                        return Err(());
                    }
                    let named = (!qualifier.is_empty())
                        .then(|| self.try_type_path(qualifier, *path_span))
                        .flatten()
                        .and_then(|other| self.res.adt_name(other));
                    let found = match named {
                        Some(other) => format!("`{other}`"),
                        None => "a variant pattern".to_owned(),
                    };
                    self.diags.error(
                        Code::TYPE_MISMATCH,
                        *path_span,
                        format!("mismatched types: expected `{}`, found {found}", self.shown(scrutinee_ty)),
                    );
                    return Err(());
                };
                if self.res.adt(def).is_some_and(|adt| adt.kind == AdtKind::Struct) {
                    refusal(self.diags, *path_span, "a tuple struct pattern");
                    return Err(());
                }
                // The pattern names the enum it is qualified with, and that name
                // has to be the scrutinee's: `E2::A` against an `E1` is a mismatch,
                // not a match on `E1::A` because the two variants share a name.
                if path.len() > 1 {
                    let qualifier = &path[..path.len() - 1];
                    match self.try_type_path(qualifier, *path_span) {
                        Some(named) if named != def => {
                            self.diags.error(
                                Code::TYPE_MISMATCH,
                                *path_span,
                                format!(
                                    "mismatched types: expected `{}`, found `{}`",
                                    self.res.adt_name(def).unwrap_or("this enum"),
                                    self.res.adt_name(named).unwrap_or("that enum")
                                ),
                            );
                            return Err(());
                        }
                        Some(_) => {}
                        None => {
                            // A pattern's qualifier that names no type is rustc's
                            // `E0433` — "failed to resolve" — not the `E0425` a type
                            // annotation gets (`pattern_unknown_qualifier` is where
                            // that was checked against rustc). Every other reason the
                            // qualifier failed keeps its own code and words: a private
                            // enum is `E0603`, not "cannot find type".
                            match self.res.item_path(self.store, self.module, qualifier, false, Namespace::Type, *path_span) {
                                Err(error) if error.code == Code::NAME_NOT_FOUND || error.code == Code::TYPE_NOT_FOUND => {
                                    let written = qualifier.join("::");
                                    self.diags.error(
                                        Code::RESOLVE_FAILED,
                                        *path_span,
                                        format!("cannot find type `{written}` in this scope"),
                                    );
                                }
                                Err(error) => self.diags.error(error.code, *path_span, error.message),
                                Ok(_) => {}
                            }
                            return Err(());
                        }
                    }
                }
                let Some(variant) = self.variant_of(def, &name) else {
                    // A variant of a *different* enum is a type mismatch; a name
                    // that no enum declares is a missing variant.
                    let qualifier = &path[..path.len().saturating_sub(1)];
                    let named_elsewhere = (!qualifier.is_empty())
                        .then(|| self.try_type_path(qualifier, *path_span))
                        .flatten()
                        .filter(|other| self.variant_of(*other, &name).is_some());
                    match named_elsewhere {
                        Some(other) => self.diags.error(
                            Code::TYPE_MISMATCH,
                            *path_span,
                            format!(
                                "mismatched types: expected `{}`, found `{}`",
                                self.res.adt_name(def).unwrap_or("this enum"),
                                self.res.adt_name(other).unwrap_or("that enum")
                            ),
                        ),
                        None => self.diags.error(
                            Code::NO_METHOD,
                            *path_span,
                            format!("cannot find variant `{name}` in {}", self.res.type_kind_name(Ty::Adt(def))),
                        ),
                    }
                    return Err(());
                };
                if path.len() > 2 {
                    refusal(self.diags, *path_span, "a qualified variant path");
                    return Err(());
                }
                let Some(field_tys) = self.variant_field_tys(def, &inst, variant) else { return Err(()) };
                let declared = self.adt(def).and_then(|adt| adt.variants.get(variant as usize).cloned());
                let tuple = declared.as_ref().is_some_and(|variant| variant.tuple);
                let named = declared.as_ref().is_some_and(|variant| variant.named);
                if named {
                    self.diags.error(
                        Code::STRUCT_VARIANT,
                        *path_span,
                        format!(
                            "expected unit struct, unit variant or constant, found struct variant `{}::{name}`",
                            self.res.adt_name(def).unwrap_or("this enum")
                        ),
                    );
                    return Err(());
                }
                // A variant declared without parentheses is a value, and one
                // declared with them is a constructor of however many fields it
                // has — zero included. The pattern has to agree, which is what
                // makes `E::A()` on a unit variant rustc's E0532 rather than a
                // match on nothing.
                if *parens != tuple {
                    let message = match tuple {
                        true => format!(
                            "expected unit struct, unit variant or constant, found tuple variant `{}::{name}`",
                            self.res.adt_name(def).unwrap_or("this enum")
                        ),
                        false => format!(
                            "expected tuple struct or tuple variant, found unit variant `{}::{name}`",
                            self.res.adt_name(def).unwrap_or("this enum")
                        ),
                    };
                    self.diags.error(Code::PATTERN_MISSING_ARGS, *path_span, message);
                    return Err(());
                }
                if args.len() != field_tys.len() {
                    let plural = |count: usize| if count == 1 { "" } else { "s" };
                    self.diags.error(
                        Code::PATTERN_FIELD_COUNT,
                        *path_span,
                        format!(
                            "this pattern has {} field{}, but the corresponding tuple variant has {} field{}",
                            args.len(),
                            plural(args.len()),
                            field_tys.len(),
                            plural(field_tys.len())
                        ),
                    );
                    return Err(());
                }
                let layout = self.res.layout(def).ok_or(())?.clone();
                let tagged = self.res.adt(def).is_none_or(|adt| adt.variants.len() > 1);
                let mut bindings = Vec::new();
                for (index, (arg, ty)) in args.iter().zip(field_tys).enumerate() {
                    let slot = layout.llvm_index(variant, index as u32).ok_or(())?;
                    let mut projections = Vec::new();
                    if deref {
                        projections.push(TProjection::Deref);
                    }
                    projections.push(TProjection::Field(slot));
                    let place = TPlace { local: scrutinee_local, projections };
                    match arg {
                        PatTree::Wild => {}
                        PatTree::Binding { name, mutable, span } => {
                            // rustc binds a payload read through a `&` as a
                            // reference to the field; a copied type keeps the
                            // by-value binding scalars always had, and any other
                            // payload binds as `&payload` where a borrow of it
                            // has a shape here (see `pattern_binding_ty`).
                            let (bind_ty, by_ref) = self.pattern_binding_ty(ty, deref, *span).ok_or(())?;
                            self.locals.push(LocalDecl {
                                name: name.clone(),
                                ty: bind_ty,
                                mutable: *mutable,
                                param: false,
                                span: *span,
                                scope: *self.scopes.last().unwrap_or(&0),
                                moved: false,
                                init: true,
                                assigned: true,
                                untyped: false,
                            });
                            let local = (self.locals.len() - 1) as LocalId;
                            let _ = place;
                            bindings.push((slot, local, by_ref));
                        }
                        other => {
                            let (what, span) = match other {
                                PatTree::Unsupported { what, span } => (what.clone(), *span),
                                _ => ("a nested pattern".to_owned(), *path_span),
                            };
                            refusal(self.diags, span, &what);
                            return Err(());
                        }
                    }
                }
                Ok(TPat::Variant { variant, bindings, tagged })
            }
            // `P { x, y: only, .. }`: the named fields of a struct, or of an
            // enum's struct variant. A field the pattern leaves out is left alone
            // only when the pattern ends with `..`, which is rustc's E0027.
            PatTree::Struct { path, path_span, fields, rest } => {
                let name = path.last().cloned().unwrap_or_default();
                let qualifier = &path[..path.len().saturating_sub(1)];
                let Some((def, variant)) = self.struct_pattern_path(path, qualifier, &name, *path_span) else {
                    return Err(());
                };
                let Some((scrutinee_def, inst)) = self.decompose(scrutinee_ty) else {
                    self.diags.error(
                        Code::TYPE_MISMATCH,
                        *path_span,
                        format!(
                            "mismatched types: expected `{}`, found a struct pattern",
                            self.shown(scrutinee_ty)
                        ),
                    );
                    return Err(());
                };
                if scrutinee_def != def {
                    self.diags.error(
                        Code::TYPE_MISMATCH,
                        *path_span,
                        format!(
                            "mismatched types: expected `{}`, found `{}`",
                            self.res.adt_name(scrutinee_def).unwrap_or("this type"),
                            self.res.adt_name(def).unwrap_or("that type")
                        ),
                    );
                    return Err(());
                }
                let declared = self.adt(def).and_then(|adt| adt.variants.get(variant as usize).cloned());
                let Some(declared) = declared else {
                    refusal(self.diags, *path_span, "a struct pattern against a shape this build does not lay out");
                    return Err(());
                };
                // A unit struct takes `P {}` and nothing else: it has named
                // fields to destructure, of which there are none.
                let unit = !declared.named && !declared.tuple && declared.fields.is_empty();
                if !declared.named && !unit {
                    self.diags.error(
                        Code::STRUCT_VARIANT,
                        *path_span,
                        format!(
                            "expected struct pattern, found tuple struct `{}`",
                            self.res.adt_name(def).unwrap_or("this type")
                        ),
                    );
                    return Err(());
                }
                let Some(field_tys) = self.variant_field_tys(def, &inst, variant) else { return Err(()) };
                let layout = self.res.layout(def).ok_or(())?.clone();
                let mut bindings = Vec::with_capacity(fields.len());
                let mut seen = vec![false; declared.fields.len()];
                for (written, subpattern) in fields {
                    let found =
                        declared.fields.iter().position(|field| field.name.as_deref() == Some(written.as_str()));
                    let Some(index) = found else {
                        self.diags.error(
                            Code::PATTERN_UNKNOWN_FIELD,
                            *path_span,
                            format!(
                                "struct `{}` does not have a field named `{written}`",
                                self.res.adt_name(def).unwrap_or("this type")
                            ),
                        );
                        return Err(());
                    };
                    if seen[index] {
                        self.diags.error(
                            Code::PATTERN_DUPLICATE_FIELD,
                            *path_span,
                            format!("field `{written}` bound multiple times in this pattern"),
                        );
                        return Err(());
                    }
                    seen[index] = true;
                    let ty = field_tys[index];
                    let slot = layout.llvm_index(variant, index as u32).ok_or(())?;
                    match subpattern {
                        PatTree::Wild => {}
                        PatTree::Binding { name, mutable, span } => {
                            let (bind_ty, by_ref) = self.pattern_binding_ty(ty, deref, *span).ok_or(())?;
                            self.locals.push(LocalDecl {
                                name: name.clone(),
                                ty: bind_ty,
                                mutable: *mutable,
                                param: false,
                                span: *span,
                                scope: *self.scopes.last().unwrap_or(&0),
                                moved: false,
                                init: true,
                                assigned: true,
                                untyped: false,
                            });
                            let local = (self.locals.len() - 1) as LocalId;
                            bindings.push((slot, local, by_ref));
                        }
                        other => {
                            let (what, span) = match other {
                                PatTree::Unsupported { what, span } => (what.clone(), *span),
                                _ => ("a nested pattern".to_owned(), *path_span),
                            };
                            refusal(self.diags, span, &what);
                            return Err(());
                        }
                    }
                }
                if !*rest {
                    if let Some(missing) = seen.iter().position(|seen| !seen) {
                        let written = declared.fields[missing].name.clone().unwrap_or_default();
                        self.diags.error(
                            Code::PATTERN_MISSING_FIELD,
                            *path_span,
                            format!("pattern does not mention field `{written}`"),
                        );
                        return Err(());
                    }
                }
                let tagged = self.res.adt(def).is_none_or(|adt| adt.variants.len() > 1);
                Ok(TPat::Variant { variant, bindings, tagged })
            }
            // `(a, b)`: a tuple has one shape, so the pattern needs no test —
            // it is the struct arm's one-variant case with the tuple's own
            // element slots. Only bindings and wilds are bound; a nested
            // pattern is refused by name, as the struct arm refuses it.
            PatTree::Tuple { elems, span } => {
                // `()` against the unit type binds nothing and matches it.
                if elems.is_empty() && matches!(self.representative(scrutinee_ty), Ty::Unit) {
                    return Ok(TPat::Wild);
                }
                let Ty::Tuple(index) = self.representative(scrutinee_ty) else {
                    self.diags.error(
                        Code::TYPE_MISMATCH,
                        *span,
                        format!(
                            "mismatched types: expected `{}`, found a tuple pattern",
                            self.shown(scrutinee_ty)
                        ),
                    );
                    return Err(());
                };
                let element_tys: Vec<Ty> = self.store.tuple_of(index).map(|elements| elements.to_vec()).unwrap_or_default();
                if elems.len() != element_tys.len() {
                    self.diags.error(
                        Code::PATTERN_FIELD_COUNT,
                        *span,
                        format!(
                            "this pattern has {} elements, but the corresponding tuple type has {}",
                            elems.len(),
                            element_tys.len()
                        ),
                    );
                    return Err(());
                }
                let mut bindings = Vec::with_capacity(elems.len());
                for (index, (element, ty)) in elems.iter().zip(element_tys.iter().copied()).enumerate() {
                    match element {
                        PatTree::Wild => {}
                        PatTree::Binding { name, mutable, span } => {
                            let (bind_ty, by_ref) = self.pattern_binding_ty(ty, deref, *span).ok_or(())?;
                            self.locals.push(LocalDecl {
                                name: name.clone(),
                                ty: bind_ty,
                                mutable: *mutable,
                                param: false,
                                span: *span,
                                scope: *self.scopes.last().unwrap_or(&0),
                                moved: false,
                                init: true,
                                assigned: true,
                                untyped: false,
                            });
                            let local = (self.locals.len() - 1) as LocalId;
                            bindings.push((index as u32, local, by_ref));
                        }
                        other => {
                            let (what, span) = match other {
                                PatTree::Unsupported { what, span } => (what.clone(), *span),
                                _ => ("a nested pattern".to_owned(), *span),
                            };
                            refusal(self.diags, span, &what);
                            return Err(());
                        }
                    }
                }
                Ok(TPat::Variant { variant: 0, bindings, tagged: false })
            }
            // `[a, b, ..]`: the length is the test, and each element is read out
            // of the slice at its own index. A rest binding (`rest @ ..`) is a
            // subslice, and a rest with elements after it needs an index counted
            // from the end; both are refused by name rather than approximated.
            PatTree::Slice { elems, rest, span } => {
                // A slice whose length the expression fixed — `&arr` over an array
                // of known size — tests as an array does; `&vec` and `&arr[..]`
                // carry no length and stay refutable.
                let (elem, array_len) = match self.representative(scrutinee_ty) {
                    Ty::Slice { elem, .. } => (elem, known_len),
                    Ty::Array { elem, len } => (elem, Some(len)),
                    other => {
                        self.diags.error(
                            Code::PATTERN_NOT_A_SLICE,
                            *span,
                            format!("expected an array or slice, found `{}`", self.shown(other)),
                        );
                        return Err(());
                    }
                };
                if let Some(at) = rest {
                    if *at != elems.len() {
                        refusal(self.diags, *span, "a slice pattern with elements after `..`");
                        return Err(());
                    }
                }
                // A shape the parser could not turn into an element is refused
                // before the length arithmetic: `[f, rest @ ..]` is not two
                // elements, so answering `E0527` for an array of one would state
                // a false length about a pattern rustc accepts.
                for element in elems.iter() {
                    if let PatTree::Unsupported { what, span } = element {
                        refusal(self.diags, *span, what);
                        return Err(());
                    }
                }
                let count = elems.len() as u64;
                let test = match (array_len, rest) {
                    (None, None) => SliceTest::Exact(count),
                    (None, Some(_)) => SliceTest::AtLeast(count),
                    (Some(len), None) if count != len => {
                        self.diags.error(
                            Code::PATTERN_SLICE_LENGTH,
                            *span,
                            format!(
                                "pattern requires {count} element{} but array has {len}",
                                if count == 1 { "" } else { "s" }
                            ),
                        );
                        return Err(());
                    }
                    (Some(len), Some(_)) if count > len => {
                        self.diags.error(
                            Code::PATTERN_SLICE_AT_LEAST,
                            *span,
                            format!(
                                "pattern requires at least {count} element{} but array has {len}",
                                if count == 1 { "" } else { "s" }
                            ),
                        );
                        return Err(());
                    }
                    (Some(_), _) => SliceTest::Always,
                };
                // A slice pattern binds its elements by value here, and rustc
                // binds them by reference (its default binding mode). For the
                // scalars that agrees on every program that reads the value; for
                // an ADT it would move a value out of a borrowed slice, so that
                // shape is refused by name rather than compiled as a copy.
                if matches!(elem, ElemTy::Adt(_)) {
                    refusal(self.diags, *span, "a slice pattern over elements that are not scalars");
                    return Err(());
                }
                let elem_ty = elem.ty();
                let mut bindings = Vec::new();
                for (index, element) in elems.iter().enumerate() {
                    match element {
                        PatTree::Wild => {}
                        PatTree::Binding { name, mutable, span } => {
                            if deref && !self.payload_copyable(elem_ty) {
                                refusal(self.diags, *span, "a payload bound through a reference");
                                return Err(());
                            }
                            self.locals.push(LocalDecl {
                                name: name.clone(),
                                ty: elem_ty,
                                mutable: *mutable,
                                param: false,
                                span: *span,
                                scope: *self.scopes.last().unwrap_or(&0),
                                moved: false,
                                init: true,
                                assigned: true,
                                untyped: false,
                            });
                            let local = (self.locals.len() - 1) as LocalId;
                            bindings.push((index as u64, local));
                        }
                        other => {
                            let (what, span) = match other {
                                PatTree::Unsupported { what, span } => (what.clone(), *span),
                                _ => ("a nested pattern inside a slice pattern".to_owned(), *span),
                            };
                            refusal(self.diags, span, &what);
                            return Err(());
                        }
                    }
                }
                Ok(TPat::Slice { test, bindings })
            }
        }
    }

    /// rustc's `E0416`: a pattern that binds one name twice has no single
    /// meaning, and the second binding would quietly win — `[x, x]` would read
    /// the last element through a name the reader takes for the first.
    fn check_pattern_bindings_unique(&mut self, pattern: &TPat) -> Result<(), ()> {
        let mut seen: Vec<String> = Vec::new();
        for local in pattern_locals(pattern) {
            let decl = &self.locals[local as usize];
            // An empty name is a synthetic slot (an `Option` tuple pattern's
            // payload, or its `_` element), never a user's binding: two of
            // them in one pattern bind nothing twice.
            if decl.name.is_empty() {
                continue;
            }
            if seen.iter().any(|name| *name == decl.name) {
                let (name, span) = (decl.name.clone(), decl.span);
                self.diags.error(
                    Code::PATTERN_BOUND_TWICE,
                    span,
                    format!("identifier `{name}` is bound more than once in the same pattern"),
                );
                return Err(());
            }
            seen.push(decl.name.clone());
        }
        Ok(())
    }

    /// The definition and variant a struct pattern's path names: a struct is its
    /// own single variant, and an enum's struct variant is named through its enum.
    fn struct_pattern_path(
        &mut self,
        path: &[String],
        qualifier: &[String],
        name: &str,
        span: Span,
    ) -> Option<(DefId, u32)> {
        if let Some(def) = self.try_type_path(path, span) {
            match self.res.adt(def) {
                Some(adt) if adt.kind == AdtKind::Struct => return Some((def, 0)),
                Some(adt) if adt.kind == AdtKind::Enum => {
                    return match self.variant_of(def, name) {
                        Some(variant) => Some((def, variant)),
                        None => {
                            self.diags.error(
                                Code::STRUCT_NOT_FOUND,
                                span,
                                format!("cannot find variant `{name}` in {}", self.res.type_kind_name(Ty::Adt(def))),
                            );
                            None
                        }
                    };
                }
                _ => {}
            }
        }
        // A variant a glob brought into scope: `use a::E::*;` makes `P { x }` a
        // pattern of the enum's struct variant.
        if path.len() == 1 {
            if let Some((def, variant)) = self.glob_variant_of(&path[0]) {
                return Some((def, variant));
            }
            if self.ambiguous_name(&path[0], Namespace::Type, span) {
                return None;
            }
        }
        if !qualifier.is_empty() {
            if let Some(def) = self.try_type_path(qualifier, span) {
                if let Some(variant) = self.variant_of(def, name) {
                    return Some((def, variant));
                }
            }
        }
        self.diags.error(
            Code::STRUCT_NOT_FOUND,
            span,
            format!("cannot find struct, variant or union type `{}` in this scope", path.join("::")),
        );
        None
    }

    fn check_exhaustive(&mut self, covered: &[Cover], scrutinee_ty: Ty, span: Span) -> Result<(), ()> {
        let all = covered.iter().any(|cover| matches!(cover, Cover::All));
        // An instantiation that is still an application names the declaration its
        // variants come from, the same way the clone does.
        let scrutinee_ty = match self.decompose(scrutinee_ty) {
            Some((def, _)) => Ty::Adt(def),
            None => scrutinee_ty,
        };
        match scrutinee_ty {
            _ if all => Ok(()),
            Ty::Adt(def) => {
                let Some(adt) = self.res.adt(def) else { return Ok(()) };
                if adt.kind != AdtKind::Enum {
                    // A `_` arm covers a struct: it has no variants to enumerate.
                    self.diags.error(
                        Code::NON_EXHAUSTIVE_MATCH,
                        span,
                        "non-exhaustive patterns: `_` not covered".to_owned(),
                    );
                    return Err(());
                }
                for (index, variant) in adt.variants.iter().enumerate() {
                    let hit = covered.iter().any(|cover| matches!(cover, Cover::Variant(v) if *v == index as u32));
                    if !hit {
                        self.diags.error(
                            Code::NON_EXHAUSTIVE_MATCH,
                            span,
                            format!("non-exhaustive patterns: `{}::{}` not covered", adt.name, variant.name),
                        );
                        return Err(());
                    }
                }
                // An enum with no variants at all is uninhabited: every match over
                // it is exhaustive, and the loop above proves it.
                Ok(())
            }
            // An `Option` is two tags and has no `adt` row to enumerate.
            Ty::Option { .. } => {
                let some = covered.iter().any(|cover| matches!(cover, Cover::Variant(0)));
                let none = covered.iter().any(|cover| matches!(cover, Cover::Variant(1)));
                match some && none {
                    true => Ok(()),
                    false => {
                        let missing = if some { "None" } else { "Some(_)" };
                        self.diags.error(
                            Code::NON_EXHAUSTIVE_MATCH,
                            span,
                            format!("non-exhaustive patterns: `{missing}` not covered"),
                        );
                        Err(())
                    }
                }
            }
            Ty::Bool => {
                let yes = covered.iter().any(|cover| matches!(cover, Cover::Bool(true)));
                let no = covered.iter().any(|cover| matches!(cover, Cover::Bool(false)));
                match yes && no {
                    true => Ok(()),
                    false => {
                        let missing = if yes { "false" } else { "true" };
                        self.diags.error(
                            Code::NON_EXHAUSTIVE_MATCH,
                            span,
                            format!("non-exhaustive patterns: `{missing}` not covered"),
                        );
                        Err(())
                    }
                }
            }
            Ty::Int(_) => {
                self.diags.error(Code::NON_EXHAUSTIVE_MATCH, span, "non-exhaustive patterns: `_` not covered");
                Err(())
            }
            other => {
                let _ = other;
                // No literal and no variant can be the only pattern here: a `_`
                // is what makes the match exhaustive.
                self.diags.error(
                    Code::NON_EXHAUSTIVE_MATCH,
                    span,
                    "non-exhaustive patterns: `_` not covered".to_owned(),
                );
                Err(())
            }
        }
    }

    /// The width a map's runtime hashes a key by: its size in bytes for a scalar,
    /// and 0 for a `&str`, whose bytes are the string's own rather than the two
    /// words a slot holds.
    fn map_key_width(&self, key: Ty) -> Option<usize> {
        match self.representative(key) {
            Ty::Str | Ty::String => Some(0),
            Ty::Bool => Some(1),
            Ty::Char => Some(4),
            Ty::Int(int) => Some((int.bits() / 8) as usize),
            _ => None,
        }
    }

    /// The type a lookup hands its key over as. rustc's `get` is generic over the
    /// borrowed key, so `m.get("a")` on a `HashMap<&str, _>` passes a `&str`; here
    /// a `&str` key is passed as one and every other key by reference.
    fn map_key_arg(&self, key: Ty) -> Option<Ty> {
        match self.representative(key) {
            Ty::Str | Ty::String => Some(Ty::Str),
            other => ElemTy::of(other).map(|elem| Ty::PrimRef { elem, mutable: false }),
        }
    }

    /// `entry(k)`'s other half: `or_insert(v)` writes `v` when the key is absent
    /// and answers the value's address either way. There is no `or_insert_with`,
    /// no `and_modify` and no `key()`: an `Entry` method this build does not
    /// implement is refused by name rather than answered with `E0599`.
    fn check_entry_or_insert(
        &mut self,
        receiver: TExpr,
        key: Ty,
        value: Ty,
        name: &str,
        args: &[ExprTree],
        span: Span,
    ) -> Result<TExpr, ()> {
        let _ = key;
        if name != "or_insert" {
            refusal(self.diags, span, &format!("an `Entry` method this build does not implement (`{name}`)"));
            return Err(());
        }
        if args.len() != 1 {
            self.diags.error(
                Code::WRONG_ARG_COUNT,
                span,
                format!("this method takes 1 argument but {} were supplied", args.len()),
            );
            return Err(());
        }
        let default = self.check_expr(&args[0], Some(value))?;
        let default = self.coerce(span, value, default)?;
        let ty = match self.representative(value) {
            Ty::Adt(def) => Ty::Ref { def, mutable: true },
            other => match ElemTy::of(other) {
                Some(elem) => Ty::PrimRef { elem, mutable: true },
                None => {
                    refusal(self.diags, span, &format!("an entry over a `{}` value", self.shown(other)));
                    return Err(());
                }
            },
        };
        Ok(TExpr { ty, span, kind: TExprKind::MapOrInsert { entry: Box::new(receiver), value: Box::new(default) } })
    }

    /// A `HashMap`'s and its `Entry`'s methods, and the shapes their answers take.
    ///
    /// The runtime hashes and compares a key without a `Hash` or an `Eq`
    /// implementation, because this build cannot call one for a key that is a
    /// built-in type and has no way to check the bounds rustc would. What a key
    /// can be is therefore a scalar whose bytes are its value, or a `&str` whose
    /// bytes are its content; any other key is refused *here*, where the map's key
    /// is a concrete type — rustc's `K: Hash + Eq` obligation, answered with a
    /// refusal that names the key instead of a table that hashes padding.
    fn check_map_method(
        &mut self,
        receiver_expr: TExpr,
        name: &str,
        args: &[ExprTree],
        span: Span,
    ) -> Option<Result<TExpr, ()>> {
        // A map is reached through a place: its block pointer is read out of the
        // struct, and a temporary has no address to read. A `&map`/`&mut map`
        // receiver is the same place one dereference further in. An `Entry` is a
        // value the program holds (it carries its key), so it needs no place.
        let base_ty = match &receiver_expr.kind {
            TExprKind::Local(local) => self.locals[*local as usize].ty,
            TExprKind::Read { .. } => receiver_expr.ty,
            _ => {
                let Ty::Adt(def) = self.representative(receiver_expr.ty) else { return None };
                let (kind, params) = self.res.builtin_kind(def)?;
                if !matches!(kind, busty_store::BuiltinKind::MapEntry) {
                    return None;
                }
                let (&key, &value) = match (params.first(), params.get(1)) {
                    (Some(key), Some(value)) => (key, value),
                    _ => return None,
                };
                return Some(self.check_entry_or_insert(receiver_expr, key, value, name, args, span));
            }
        };
        let (mut place, def) = match self.representative(base_ty) {
            // `Box<HashMap<…>>` reaches the map through the box, as rustc's
            // auto-deref does.
            Ty::Box(id) => {
                let Some(pointee) = self.store.pointee_of(id) else {
                    refusal(self.diags, span, &format!("`{name}` on a box with no pointee"));
                    return Some(Err(()));
                };
                let Ty::Adt(def) = self.representative(pointee) else { return None };
                if !matches!(self.res.builtin_kind(def), Some((busty_store::BuiltinKind::HashMap, _))) {
                    return None;
                }
                (
                    match &receiver_expr.kind {
                        TExprKind::Local(local) => TPlace { local: *local, projections: vec![TProjection::Deref] },
                        TExprKind::Read { place } => {
                            let mut place = place.clone();
                            place.projections.push(TProjection::Deref);
                            place
                        }
                        _ => return None,
                    },
                    def,
                )
            }
            Ty::Adt(def) => (
                match &receiver_expr.kind {
                    TExprKind::Local(local) => TPlace { local: *local, projections: Vec::new() },
                    TExprKind::Read { place } => place.clone(),
                    _ => return None,
                },
                def,
            ),
            Ty::Ref { def, .. } => (
                match &receiver_expr.kind {
                    TExprKind::Local(local) => TPlace { local: *local, projections: vec![TProjection::Deref] },
                    TExprKind::Read { place } => {
                        let mut place = place.clone();
                        place.projections.push(TProjection::Deref);
                        place
                    }
                    _ => return None,
                },
                def,
            ),
            _ => return None,
        };
        let (kind, params) = self.res.builtin_kind(def)?;
        if !matches!(kind, busty_store::BuiltinKind::HashMap | busty_store::BuiltinKind::MapEntry) {
            return None;
        }
        let (&key, &value) = match (params.first(), params.get(1)) {
            (Some(key), Some(value)) => (key, value),
            _ => {
                refusal(self.diags, span, "a `HashMap` instantiation with no key or no value");
                return Some(Err(()));
            }
        };

        let value_elem = match ElemTy::of(self.representative(value)) {
            Some(elem) => elem,
            None => {
                refusal(
                    self.diags,
                    span,
                    &format!(
                        "a `HashMap` of `{}` values (a map's value is a number, a bool, a char, a struct or an enum here)",
                        self.shown(value)
                    ),
                );
                return Some(Err(()));
            }
        };
        let key_width = match self.map_key_width(key) {
            Some(width) => width,
            None => {
                refusal(
                    self.diags,
                    span,
                    &format!(
                        "a `HashMap` keyed by `{}` (this build hashes an integer, a `bool`, a `char`, a `&str` or a `String`; a `Hash` and `Eq` implementation is not a bound it can check, and hashing a struct's padding would be a wrong table rather than a missing one)",
                        self.shown(key)
                    ),
                );
                return Some(Err(()));
            }
        };
        let _ = key_width;
        let arity = |expected: usize, checker: &mut Self| -> bool {
            if args.len() == expected {
                return true;
            }
            checker.diags.error(
                Code::WRONG_ARG_COUNT,
                span,
                format!("this method takes {expected} argument{} but {} were supplied", if expected == 1 { "" } else { "s" }, args.len()),
            );
            false
        };
        match kind {
            busty_store::BuiltinKind::MapEntry => {
                return Some(self.check_entry_or_insert(receiver_expr, key, value, name, args, span));
            }
            _ => {
                match name {
                    "insert" => {
                        if !arity(2, self) {
                            return Some(Err(()));
                        }
                        if let Err(()) = self.check_place_can_write(&place, span, false) {
                            return Some(Err(()));
                        }
                        let key_expr = match self.check_expr(&args[0], Some(key)) {
                            Ok(key_expr) => key_expr,
                            Err(()) => return Some(Err(())),
                        };
                        let key_expr = match self.coerce(span, key, key_expr) {
                            Ok(key_expr) => key_expr,
                            Err(()) => return Some(Err(())),
                        };
                        let value_expr = match self.check_expr(&args[1], Some(value)) {
                            Ok(value_expr) => value_expr,
                            Err(()) => return Some(Err(())),
                        };
                        let value_expr = match self.coerce(span, value, value_expr) {
                            Ok(value_expr) => value_expr,
                            Err(()) => return Some(Err(())),
                        };
                        Some(Ok(TExpr {
                            ty: Ty::Option { elem: value_elem },
                            span,
                            kind: TExprKind::MapInsert { map: place, map_ty: Ty::Adt(def), key: Box::new(key_expr), value: Box::new(value_expr) },
                        }))
                    }
                    // `entry(k)` takes the key by value — it is the map's key that
                    // a later insert would store — and answers the probe's pair.
                    "entry" => {
                        if !arity(1, self) {
                            return Some(Err(()));
                        }
                        if let Err(()) = self.check_place_can_write(&place, span, false) {
                            return Some(Err(()));
                        }
                        let key_expr = match self.check_expr(&args[0], Some(key)) {
                            Ok(key_expr) => key_expr,
                            Err(()) => return Some(Err(())),
                        };
                        let key_expr = match self.coerce(span, key, key_expr) {
                            Ok(key_expr) => key_expr,
                            Err(()) => return Some(Err(())),
                        };
                        let Some(entry_template) = self.res.builtins.map_entry else {
                            refusal(self.diags, span, "the prelude's `Entry` type, which did not register");
                            return Some(Err(()));
                        };
                        let Some(entry) = self.res.instantiate(self.store, entry_template, &[key, value]) else {
                            refusal(self.diags, span, "an `Entry` instantiation that did not close");
                            return Some(Err(()));
                        };
                        let ty = Ty::Adt(entry);
                        Some(Ok(TExpr {
                            ty,
                            span,
                            kind: TExprKind::MapEntryNew { map: place, map_ty: Ty::Adt(def), key: Box::new(key_expr), entry: ty },
                        }))
                    }
                    "get" | "get_mut" | "contains_key" | "remove" => {
                        if !arity(1, self) {
                            return Some(Err(()));
                        }
                        let mutable = matches!(name, "get_mut" | "remove" | "entry");
                        if mutable {
                            if let Err(()) = self.check_place_can_write(&place, span, false) {
                                return Some(Err(()));
                            }
                        }
                        let Some(arg_ty) = self.map_key_arg(key) else {
                            refusal(self.diags, span, &format!("a map lookup by `{}`", self.shown(key)));
                            return Some(Err(()));
                        };
                        let key_expr = match self.check_expr_temp_ok(&args[0], Some(arg_ty)) {
                            Ok(key_expr) => key_expr,
                            Err(()) => return Some(Err(())),
                        };
                        let key_expr = match self.coerce(span, arg_ty, key_expr) {
                            Ok(key_expr) => key_expr,
                            Err(()) => return Some(Err(())),
                        };
                        let key_expr = Box::new(key_expr);
                        let made = match name {
                            "get" => TExpr {
                                ty: Ty::OptRef { elem: value_elem, mutable: false },
                                span,
                                kind: TExprKind::MapGet { map: place, map_ty: Ty::Adt(def), key: key_expr, mutable: false },
                            },
                            "get_mut" => TExpr {
                                ty: Ty::OptRef { elem: value_elem, mutable: true },
                                span,
                                kind: TExprKind::MapGet { map: place, map_ty: Ty::Adt(def), key: key_expr, mutable: true },
                            },
                            "contains_key" => TExpr {
                                ty: Ty::Bool,
                                span,
                                kind: TExprKind::MapContains { map: place, map_ty: Ty::Adt(def), key: key_expr },
                            },
                            "remove" => TExpr {
                                ty: Ty::Option { elem: value_elem },
                                span,
                                kind: TExprKind::MapRemove { map: place, map_ty: Ty::Adt(def), key: key_expr },
                            },
                            _ => {
                                refusal(self.diags, span, &format!("a `HashMap` method this build does not implement (`{name}`)"));
                                return Some(Err(()));
                            }
                        };
                        Some(Ok(made))
                    }
                    "len" => {
                        if !arity(0, self) {
                            return Some(Err(()));
                        }
                        let read = TExpr {
                            ty: Ty::Adt(def),
                            span: receiver_expr.span,
                            kind: TExprKind::MapIter { map: place, map_ty: Ty::Adt(def) },
                        };
                        Some(Ok(TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::MapLen(Box::new(read)) }))
                    }
                    "iter" => {
                        if !arity(0, self) {
                            return Some(Err(()));
                        }
                        // The iterator is the borrow it walks: there is no `Iter`
                        // type here, and a `for` loop over a map reads the table's
                        // slots directly.
                        let ty = Ty::Ref { def, mutable: false };
                        Some(Ok(TExpr { ty, span, kind: TExprKind::MapIter { map: place, map_ty: Ty::Adt(def) } }))
                    }
                    other => {
                        refusal(self.diags, span, &format!("a `HashMap` method this build does not implement (`{other}`)"));
                        Some(Err(()))
                    }
                }
            }
        }
    }

    /// `HashMap::new()`: the key's and the value's types come from the annotation,
    /// as a vector's element does — rustc's E0282 is what a program without one
    /// gets here too.
    fn check_map_ctor(
        &mut self,
        callee: &[String],
        args: &[ExprTree],
        expected: Option<Ty>,
        span: Span,
    ) -> Option<Result<TExpr, ()>> {
        let [head, item] = callee else { return None };
        if head != "HashMap" {
            return None;
        }
        // The path names the template; the annotation names the instantiation, and
        // it is the instantiation that carries the key and the value.
        let def = self.try_type_path(&callee[..1], span)?;
        if !matches!(self.res.builtin_kind(def), Some((busty_store::BuiltinKind::HashMap, _))) {
            return None;
        }
        match item.as_str() {
            "new" => {}
            other => {
                refusal(self.diags, span, &format!("a `HashMap` constructor this build does not implement (`{other}`)"));
                return Some(Err(()));
            }
        }
        if !args.is_empty() {
            self.diags.error(
                Code::WRONG_ARG_COUNT,
                span,
                format!("this function takes 0 arguments but {} were supplied", args.len()),
            );
            return Some(Err(()));
        }
        // The expected type is where the two parameters come from: a `HashMap<K, V>`
        // annotation, or rustc's "type annotations needed".
        let Some(ty) = expected.map(|expected| self.representative(expected)) else {
            self.diags.error(Code::TYPE_ANNOTATION_NEEDED, span, "type annotations needed".to_owned());
            return Some(Err(()));
        };
        let Some((busty_store::BuiltinKind::HashMap, params)) = self.res.builtin_kind(match ty {
            Ty::Adt(def) => def,
            _ => 0,
        }) else {
            self.diags.error(
                Code::TYPE_MISMATCH,
                span,
                format!("mismatched types: expected `{}`, found `HashMap<_, _>`", self.shown(ty)),
            );
            return Some(Err(()));
        };
        let (&key, &value) = match (params.first(), params.get(1)) {
            (Some(key), Some(value)) => (key, value),
            _ => {
                self.diags.error(Code::TYPE_ANNOTATION_NEEDED, span, "type annotations needed".to_owned());
                return Some(Err(()));
            }
        };
        // The bound is judged here, at the constructor, as well as at every method
        // call: a map that is made and never used would otherwise reach codegen and
        // be refused there, at no source line at all.
        if self.map_key_width(key).is_none() {
            refusal(
                self.diags,
                span,
                &format!(
                    "a `HashMap` keyed by `{}` (this build hashes an integer, a `bool`, a `char`, a `&str` or a `String`; a `Hash` and `Eq` implementation is not a bound it can check, and hashing a struct's padding would be a wrong table rather than a missing one)",
                    self.shown(key)
                ),
            );
            return Some(Err(()));
        }
        if ElemTy::of(self.representative(value)).is_none() {
            refusal(
                self.diags,
                span,
                &format!(
                    "a `HashMap` of `{}` values (a map's value is a number, a bool, a char, a struct or an enum here)",
                    self.shown(value)
                ),
            );
            return Some(Err(()));
        }
        // A value that owns a buffer needs element glue to give it back, and the
        // map's free walks the table's blocks and nothing inside them: accepting
        // the shape would leak one buffer per entry alive at drop. A vector value is
        // refused above for the same reason, and a struct holding one is refused
        // here.
        if matches!(self.representative(value), Ty::Adt(def) if self.adt_owns_a_buffer(def)) {
            refusal(
                self.diags,
                span,
                &format!(
                    "a `HashMap` of `{}` values (a value that owns a buffer needs element glue this build does not have)",
                    self.shown(value)
                ),
            );
            return Some(Err(()));
        }
        Some(Ok(TExpr { ty, span, kind: TExprKind::MapNew { key, value } }))
    }

    /// The width a `BTreeMap` key orders by: its size for a scalar, 0 for a
    /// `&str` (content order), and 0 for a `String` (content order, the same
    /// words as a `&str` in its map slot).
    fn btree_key_width(&self, key: Ty) -> Option<usize> {
        match self.representative(key) {
            Ty::Str | Ty::String => Some(0),
            Ty::Bool => Some(1),
            Ty::Char => Some(4),
            Ty::Int(int) => Some((int.bits() / 8) as usize),
            _ => None,
        }
    }

    /// `BTreeMap::new()`, beside `check_map_ctor`: the key and value come from
    /// the annotation, and a key this build does not order is refused here.
    fn check_btree_ctor(
        &mut self,
        callee: &[String],
        args: &[ExprTree],
        expected: Option<Ty>,
        span: Span,
    ) -> Option<Result<TExpr, ()>> {
        let [head, item] = callee else { return None };
        if head != "BTreeMap" {
            return None;
        }
        let def = self.try_type_path(&callee[..1], span)?;
        if !matches!(self.res.builtin_kind(def), Some((busty_store::BuiltinKind::BTreeMap, _))) {
            return None;
        }
        match item.as_str() {
            "new" => {}
            other => {
                refusal(self.diags, span, &format!("a `BTreeMap` constructor this build does not implement (`{other}`)"));
                return Some(Err(()));
            }
        }
        if !args.is_empty() {
            self.diags.error(Code::WRONG_ARG_COUNT, span, format!("this function takes 0 arguments but {} were supplied", args.len()));
            return Some(Err(()));
        }
        let Some(ty) = expected.map(|expected| self.representative(expected)) else {
            self.diags.error(Code::TYPE_ANNOTATION_NEEDED, span, "type annotations needed".to_owned());
            return Some(Err(()));
        };
        let Some((busty_store::BuiltinKind::BTreeMap, params)) = self.res.builtin_kind(match ty {
            Ty::Adt(def) => def,
            _ => 0,
        }) else {
            self.diags.error(Code::TYPE_MISMATCH, span, format!("mismatched types: expected `{}`, found `BTreeMap<_, _>`", self.shown(ty)));
            return Some(Err(()));
        };
        let (&key, &value) = match (params.first(), params.get(1)) {
            (Some(key), Some(value)) => (key, value),
            _ => {
                self.diags.error(Code::TYPE_ANNOTATION_NEEDED, span, "type annotations needed".to_owned());
                return Some(Err(()));
            }
        };
        if self.btree_key_width(key).is_none() {
            refusal(self.diags, span, &format!("a `BTreeMap` keyed by `{}` (this build orders an integer, a `bool`, a `char`, a `&str` or a `String`; an `Ord` implementation is not a bound it can check)", self.shown(key)));
            return Some(Err(()));
        }
        if ElemTy::of(self.representative(value)).is_none() {
            refusal(self.diags, span, &format!("a `BTreeMap` of `{}` values (a map's value is a number, a bool, a char, a struct or an enum here)", self.shown(value)));
            return Some(Err(()));
        }
        if matches!(self.representative(value), Ty::Adt(def) if self.adt_owns_a_buffer(def)) {
            refusal(self.diags, span, &format!("a `BTreeMap` of `{}` values (a value that owns a buffer needs element glue this build does not have)", self.shown(value)));
            return Some(Err(()));
        }
        Some(Ok(TExpr { ty, span, kind: TExprKind::BTreeNew { key, value } }))
    }

    /// `Cow<str>::as_ref`: the borrowed text, or the owned text's view.
    /// Beside `check_btree_method`, for the same reason: the view is the
    /// checker's own `CowView`, which no declared method body can write
    /// (the borrowed half is a bare parameter's default). Any other `Cow`
    /// method is left to the ordinary lookup, which refuses it as missing
    /// `into_owned` is the by-value half beside it. `to_mut` still refuses
    /// as a missing method: it needs a `&mut` owned conversion this build
    /// does not lower, and naming it `E0599` is the same refusal every
    /// other unimplemented method gets.
    fn check_cow_method(
        &mut self,
        receiver_expr: TExpr,
        name: &str,
        args: &[ExprTree],
        span: Span,
    ) -> Option<Result<TExpr, ()>> {
        // `Cow<str>::into_owned`: the owned half, or a copy of the borrowed
        // text. By value, like rustc's; the `CowView`+`StrToString` lowering
        // is the of-copy half, done in MIR over the tag.
        if name == "into_owned" && args.is_empty() {
            let cow = self.res.builtins.cow?;
            let (template, cargs) = self.res.decompose(self.representative(receiver_expr.ty))?;
            if template != cow || cargs.len() != 1 || self.representative(cargs[0]) != Ty::Str {
                return None;
            }
            return Some(Ok(TExpr { ty: Ty::String, span, kind: TExprKind::CowIntoOwned(Box::new(receiver_expr)) }));
        }
        if name != "as_ref" || !args.is_empty() {
            return None;
        }
        // The receiver's type may be an application (`Cow<str>` is `Ty::App`
        // until finalised), so decompose the representative itself rather
        // than expecting an `Adt` def.
        let cow = self.res.builtins.cow?;
        let (template, cargs) = self.res.decompose(self.representative(receiver_expr.ty))?;
        if template != cow || cargs.len() != 1 || self.representative(cargs[0]) != Ty::Str {
            return None;
        }
        Some(Ok(TExpr {
            ty: Ty::Str,
            span,
            kind: TExprKind::CowView { value: Box::new(receiver_expr) },
        }))
    }

    /// A `BTreeMap`'s and its entry's methods, beside `check_map_method`.
    fn check_btree_method(
        &mut self,
        receiver_expr: TExpr,
        name: &str,
        args: &[ExprTree],
        span: Span,
    ) -> Option<Result<TExpr, ()>> {
        let base_ty = match &receiver_expr.kind {
            TExprKind::Local(local) => match receiver_expr.ty {
                Ty::Adt(def) => (TPlace { local: *local, projections: Vec::new() }, def),
                Ty::Ref { def, .. } => (TPlace { local: *local, projections: vec![TProjection::Deref] }, def),
                Ty::Box(_) => match self.representative(receiver_expr.ty) {
                    Ty::Adt(def) => (TPlace { local: *local, projections: vec![TProjection::Deref] }, def),
                    _ => return None,
                },
                _ => return None,
            },
            TExprKind::Read { place } => match receiver_expr.ty {
                Ty::Adt(def) => (place.clone(), def),
                Ty::Ref { def, .. } => {
                    let mut place = place.clone();
                    place.projections.push(TProjection::Deref);
                    (place, def)
                }
                _ => return None,
            },
            _ => return None,
        };
        let (place, def) = base_ty;
        let (kind, params) = self.res.builtin_kind(def)?;
        if !matches!(kind, busty_store::BuiltinKind::BTreeMap) {
            return None;
        }
        let (&key, &value) = match (params.first(), params.get(1)) {
            (Some(key), Some(value)) => (key, value),
            _ => {
                refusal(self.diags, span, "a `BTreeMap` instantiation with no key or no value");
                return Some(Err(()));
            }
        };
        let value_elem = match ElemTy::of(self.representative(value)) {
            Some(elem) => elem,
            None => {
                refusal(self.diags, span, &format!("a `BTreeMap` of `{}` values (a map's value is a number, a bool, a char, a struct or an enum here)", self.shown(value)));
                return Some(Err(()));
            }
        };
        if self.btree_key_width(key).is_none() {
            refusal(self.diags, span, &format!("a `BTreeMap` keyed by `{}` (this build orders an integer, a `bool`, a `char`, a `&str` or a `String`; an `Ord` implementation is not a bound it can check)", self.shown(key)));
            return Some(Err(()));
        }
        let arity = |expected: usize, checker: &mut Self| -> bool {
            if args.len() == expected {
                return true;
            }
            checker.diags.error(Code::WRONG_ARG_COUNT, span, format!("this method takes {expected} argument{} but {} were supplied", if expected == 1 { "" } else { "s" }, args.len()));
            false
        };
        match name {
            "insert" => {
                if !arity(2, self) {
                    return Some(Err(()));
                }
                if let Err(()) = self.check_place_can_write(&place, span, false) {
                    return Some(Err(()));
                }
                let key_expr = match self.check_expr(&args[0], Some(key)) {
                    Ok(k) => k,
                    Err(()) => return Some(Err(())),
                };
                let key_expr = match self.coerce(span, key, key_expr) {
                    Ok(k) => k,
                    Err(()) => return Some(Err(())),
                };
                let value_expr = match self.check_expr(&args[1], Some(value)) {
                    Ok(v) => v,
                    Err(()) => return Some(Err(())),
                };
                let value_expr = match self.coerce(span, value, value_expr) {
                    Ok(v) => v,
                    Err(()) => return Some(Err(())),
                };
                Some(Ok(TExpr {
                    ty: Ty::Option { elem: value_elem },
                    span,
                    kind: TExprKind::BTreeInsert { map: place, map_ty: Ty::Adt(def), key: Box::new(key_expr), value: Box::new(value_expr) },
                }))
            }
            "entry" => {
                if !arity(1, self) {
                    return Some(Err(()));
                }
                if let Err(()) = self.check_place_can_write(&place, span, false) {
                    return Some(Err(()));
                }
                let key_expr = match self.check_expr(&args[0], Some(key)) {
                    Ok(k) => k,
                    Err(()) => return Some(Err(())),
                };
                let key_expr = match self.coerce(span, key, key_expr) {
                    Ok(k) => k,
                    Err(()) => return Some(Err(())),
                };
                let Some(entry_template) = self.res.builtins.btreemap else {
                    refusal(self.diags, span, "the prelude's `BTreeEntry` type, which did not register");
                    return Some(Err(()));
                };
                let _ = entry_template;
                // The entry type is the `BTreeEntry<K, V>` instantiation: resolve
                // it through the `btree_map::BTreeEntry` alias the prelude keeps.
                let entry = self.btree_entry_ty(key, value, span);
                let Some(entry) = entry else {
                    refusal(self.diags, span, "a `BTreeEntry` instantiation that did not close");
                    return Some(Err(()));
                };
                let ty = Ty::Adt(entry);
                Some(Ok(TExpr {
                    ty,
                    span,
                    kind: TExprKind::BTreeEntryNew { map: place, map_ty: Ty::Adt(def), key: Box::new(key_expr), entry: ty },
                }))
            }
            "get" | "get_mut" | "contains_key" | "remove" => {
                if !arity(1, self) {
                    return Some(Err(()));
                }
                let mutable = matches!(name, "get_mut" | "remove");
                if mutable {
                    if let Err(()) = self.check_place_can_write(&place, span, false) {
                        return Some(Err(()));
                    }
                }
                let Some(arg_ty) = self.map_key_arg(key) else {
                    refusal(self.diags, span, &format!("a map lookup by `{}`", self.shown(key)));
                    return Some(Err(()));
                };
                let key_expr = match self.check_expr_temp_ok(&args[0], Some(arg_ty)) {
                    Ok(k) => k,
                    Err(()) => return Some(Err(())),
                };
                let key_expr = match self.coerce(span, arg_ty, key_expr) {
                    Ok(k) => k,
                    Err(()) => return Some(Err(())),
                };
                let key_expr = Box::new(key_expr);
                let made = match name {
                    "get" => TExpr { ty: Ty::OptRef { elem: value_elem, mutable: false }, span, kind: TExprKind::BTreeGet { map: place, map_ty: Ty::Adt(def), key: key_expr, mutable: false } },
                    "get_mut" => TExpr { ty: Ty::OptRef { elem: value_elem, mutable: true }, span, kind: TExprKind::BTreeGet { map: place, map_ty: Ty::Adt(def), key: key_expr, mutable: true } },
                    "contains_key" => TExpr { ty: Ty::Bool, span, kind: TExprKind::BTreeContains { map: place, map_ty: Ty::Adt(def), key: key_expr } },
                    "remove" => TExpr { ty: Ty::Option { elem: value_elem }, span, kind: TExprKind::BTreeRemove { map: place, map_ty: Ty::Adt(def), key: key_expr } },
                    _ => unreachable!("guarded by the match above"),
                };
                Some(Ok(made))
            }
            "len" => {
                if !arity(0, self) {
                    return Some(Err(()));
                }
                Some(Ok(TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::BTreeLen(Box::new(receiver_expr)) }))
            }
            "iter" => {
                if !arity(0, self) {
                    return Some(Err(()));
                }
                let ty = Ty::Ref { def, mutable: false };
                Some(Ok(TExpr { ty, span, kind: TExprKind::BTreeIter { map: place, map_ty: Ty::Adt(def), index: 0 } }))
            }
            other => {
                refusal(self.diags, span, &format!("a `BTreeMap` method this build does not implement (`{other}`)"));
                Some(Err(()))
            }
        }
    }

    /// The `BTreeEntry` instantiation an `entry` call answers: the alias
    /// template the prelude re-exports, reached by its module path.
    fn btree_entry_ty(&mut self, key: Ty, value: Ty, span: Span) -> Option<DefId> {
        let _ = span;
        let collections = self.res.module_path(self.store, self.module, &["std".to_owned(), "collections".to_owned(), "btree_map".to_owned()], false, Span::DUMMY).ok()?;
        let template = self.res.lookup_type(self.store, collections, "BTreeEntry")?;
        self.res.instantiate(self.store, template, &[key, value])
    }

    /// `e.or_insert(v)` on a `BTreeEntry`: writes in sorted position.
    fn check_btree_entry_or_insert(
        &mut self,
        receiver: TExpr,
        key: Ty,
        value: Ty,
        name: &str,
        args: &[ExprTree],
        span: Span,
    ) -> Result<TExpr, ()> {
        let _ = key;
        if name != "or_insert" {
            refusal(self.diags, span, &format!("a `BTreeEntry` method this build does not implement (`{name}`)"));
            return Err(());
        }
        if args.len() != 1 {
            self.diags.error(Code::WRONG_ARG_COUNT, span, format!("this method takes 1 argument but {} were supplied", args.len()));
            return Err(());
        }
        let default = self.check_expr(&args[0], Some(value))?;
        let default = self.coerce(span, value, default)?;
        let ty = match self.representative(value) {
            Ty::Adt(def) => Ty::Ref { def, mutable: true },
            other => match ElemTy::of(other) {
                Some(elem) => Ty::PrimRef { elem, mutable: true },
                None => {
                    refusal(self.diags, span, &format!("an entry over a `{}` value", self.shown(other)));
                    return Err(());
                }
            },
        };
        Ok(TExpr { ty, span, kind: TExprKind::BTreeOrInsert { entry: Box::new(receiver), value: Box::new(default) } })
    }

    /// Whether `ty` is a `BTreeEntry<K, V>` value, and its def.
    fn btree_entry_def_of(&self, ty: Ty) -> Option<DefId> {
        let Ty::Adt(def) = self.representative(ty) else { return None };
        // The entry template: resolve by path equality with the map's own
        // instantiation table — an entry def whose instance args are two and
        // whose template is the prelude's `BTreeEntry` alias. The alias is
        // found once through `check_btree_method`'s path; here the cheaper
        // test is that the def instantiates a template named `BTreeEntry`.
        let (template, args) = self.res.decompose(Ty::Adt(def))?;
        if args.len() == 2 && self.store.def_name(template).is_some_and(|name| name == "BTreeEntry") {
            Some(def)
        } else {
            None
        }
    }

    /// `Vec::new()` and `Vec::with_capacity(n)`: the two ways a vector is made.
    /// Neither names its element type, so the annotation is where the element
    /// comes from — rustc's E0282 is what a program without one gets, and this
    /// build refuses the same shape with the same code.
    fn check_vec_ctor(
        &mut self,
        callee: &[String],
        args: &[ExprTree],
        expected: Option<Ty>,
        span: Span,
    ) -> Option<Result<TExpr, ()>> {
        let [head, item] = callee else { return None };
        if head != "Vec" || !matches!(item.as_str(), "new" | "with_capacity") {
            return None;
        }
        // A crate's own `Vec` — a type or a binding — shadows the built-in one,
        // exactly as it shadows a prelude name of rustc's.
        if self.lookup_local("Vec").is_some() || self.res.lookup_type(self.store, self.module, "Vec").is_some() {
            return None;
        }
        let elem = match expected.map(|ty| self.representative(ty)) {
            Some(Ty::Vec { elem }) => elem,
            // An annotation that is not a vector is a mismatch, not a missing
            // annotation: rustc's E0308 for `let x: i64 = Vec::new()`.
            Some(other) => {
                self.diags.error(
                    Code::TYPE_MISMATCH,
                    span,
                    format!("mismatched types: expected `{}`, found `Vec<_>`", self.shown(other)),
                );
                return Some(Err(()));
            }
            None => {
                self.diags.error(Code::TYPE_ANNOTATION_NEEDED, span, "type annotations needed".to_owned());
                return Some(Err(()));
            }
        };
        let capacity = match item.as_str() {
            "new" => {
                if !args.is_empty() {
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this function takes 0 arguments but {} were supplied", args.len()),
                    );
                    return Some(Err(()));
                }
                None
            }
            _ => {
                if args.len() != 1 {
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this function takes 1 argument but {} were supplied", args.len()),
                    );
                    return Some(Err(()));
                }
                let cap = match self.check_expr(&args[0], Some(Ty::Int(IntTy::Usize))) {
                    Ok(cap) => cap,
                    Err(()) => return Some(Err(())),
                };
                let cap = match self.coerce(span, Ty::Int(IntTy::Usize), cap) {
                    Ok(cap) => cap,
                    Err(()) => return Some(Err(())),
                };
                Some(Box::new(cap))
            }
        };
        Some(Ok(TExpr { ty: Ty::Vec { elem }, span, kind: TExprKind::VecNew { elem, capacity } }))
    }

    /// A method argument, checked where a borrow of a literal is admitted: a
    /// method call is the other place `unwrap_or(&0)` is written, and the slot the
    /// literal gets lives only for the call.
    fn check_expr_temp_ok(&mut self, expr: &ExprTree, expected: Option<Ty>) -> Result<TExpr, ()> {
        let saved = self.temp_ref_ok;
        self.temp_ref_ok = true;
        let checked = self.check_expr(expr, expected);
        self.temp_ref_ok = saved;
        checked
    }

    /// An operation that rustc only admits inside an `unsafe` block. The block is
    /// a scope this check stops policing; nothing about the lowering changes.
    /// A call to an `unsafe fn` is itself unsafe: rustc asks for the block at
    /// the call, whatever the body may do without one.
    fn require_unsafe_callee(&mut self, def: DefId, span: Span) -> Result<(), ()> {
        let unsafe_fn = self.store.defs.get(def as usize).is_some_and(|row| row.sig & def_sig::UNSAFE != 0);
        if unsafe_fn {
            let name = self.store.def_name(def).unwrap_or("this function").to_owned();
            self.require_unsafe(span, &format!("a call to the unsafe function `{name}`"))?;
        }
        Ok(())
    }

    fn require_unsafe(&mut self, span: Span, what: &str) -> Result<(), ()> {
        if self.unsafe_depth > 0 {
            return Ok(());
        }
        self.diags.error(
            Code::UNSAFE_OP,
            span,
            format!("{what} is unsafe and requires an `unsafe` block"),
        );
        Err(())
    }

    /// The pointee of a `*` this build reads directly: a reference to a number, or
    /// a raw pointer inside an `unsafe` block. `None` means the `*` is the place
    /// walk's question — a `&T` to a struct, a `Box`, or a user `Deref`.
    fn deref_scalar_pointee(&mut self, ty: Ty, span: Span) -> Result<Option<Ty>, ()> {
        Ok(match self.representative(ty) {
            Ty::PrimRef { elem, .. } => Some(elem.ty()),
            Ty::RawPtr { elem, .. } => {
                self.require_unsafe(span, "a raw-pointer dereference")?;
                Some(elem.ty())
            }
            _ => None,
        })
    }

    fn check_expr(&mut self, expr: &ExprTree, expected: Option<Ty>) -> Result<TExpr, ()> {
        // A trait object is not an inference hint: nothing about `dyn Trait` says
        // what the value that becomes one is, so the inner expression is checked
        // with no expected type and the coercion — which does know the concrete
        // type — is what turns the result into the object.
        if let Some(want @ Ty::Dyn { .. }) = expected.map(|ty| self.representative(ty)) {
            // A borrow of a temporary coerced to a trait object (`&Circ {..} as
            // &dyn Shape` spelled as an annotation): the inner check needs to
            // know a reference is wanted, or the borrow is refused before the
            // coercion can see it. Pass the concrete reference the coercion
            // will unsize from, not the `dyn` itself.
            let value = match &expr.kind {
                ExprKind::Ref { .. } => {
                    let saved = self.temp_ref_ok;
                    self.temp_ref_ok = true;
                    let checked = self.check_expr_inner(expr, Some(want));
                    self.temp_ref_ok = saved;
                    checked?
                }
                _ => self.check_expr_inner(expr, None)?,
            };
            return self.coerce(expr.span, want, value);
        }
        self.check_expr_inner(expr, expected)
    }

    fn check_expr_inner(&mut self, expr: &ExprTree, expected: Option<Ty>) -> Result<TExpr, ()> {
        let span = expr.span;
        // An `unsafe` block is a scope and nothing else: what it admits is a
        // raw-pointer read or write, and its value is its body's.
        if let ExprKind::Unsafe(inner) = &expr.kind {
            self.unsafe_depth += 1;
            let checked = self.check_expr(inner, expected);
            self.unsafe_depth -= 1;
            return checked;
        }
        if let ExprKind::Call(payload) = &expr.kind {
            let CallExpr { callee, callee_span, type_args, args } = &**payload;
            // A built-in constructor has no item whose instantiation the written
            // arguments could settle, so they are refused by name rather than
            // dropped: `Some::<u64>(3u8)` and `Vec::new::<u64>()` compiled here and
            // are `E0308`/`E0107` under rustc, which is a program built from an
            // answer this compiler invented.
            if !type_args.is_empty() && self.is_builtin_ctor(callee) {
                self.diags.error(
                    Code::UNSUPPORTED,
                    *callee_span,
                    format!(
                        "`{}` with explicit type arguments (`::<…>`) is not implemented in this build: a built-in constructor is read at the expected type, so it has no instantiation for them to settle",
                        callee.join("::")
                    ),
                );
                return Err(());
            }
            // `Some(value)` is the built-in option's constructor: it is not an
            // item, so it is read here, at the expected type.
            if callee.len() == 1 && callee[0] == "Some" && self.res.lookup_value(self.store, self.module, "Some").is_none() {
                return self.check_some(args, expected, span);
            }
            // `Ok(value)` and `Err(error)` are the `Ok`/`Err` a crate's prelude
            // brings into scope. rustc's prelude re-exports them from
            // `std::result::Result`; this build reaches that enum by its path, and
            // picks the enum at the expected type first, because `core::fmt`'s
            // `Result` declares variants of the same two names and a `fmt` method
            // ends `Ok(())` in it.
            if callee.len() == 1
                && matches!(callee[0].as_str(), "Ok" | "Err")
                && self.res.lookup_value(self.store, self.module, &callee[0]).is_none()
            {
                return self.check_result_variant(&callee[0], args, expected, span);
            }
            // `String::new()` and `String::from(s)` are the two ways a program
            // makes one: `String` is a built-in type here, so nothing declares
            // them. A crate that declares its own `String` shadows both.
            if let [qualifier, item] = callee.as_slice() {
                if qualifier == "String"
                    && self.res.lookup_type(self.store, self.module, "String").is_none()
                    && matches!(item.as_str(), "new" | "from")
                {
                    return self.check_string_ctor(item, args, span);
                }
            }
            // A vector constructor is recognised before any path is resolved:
            // `Vec` is a built-in type here, so nothing declares `new`.
            if let Some(made) = self.check_vec_ctor(callee, args, expected, span) {
                return made;
            }
            if let Some(made) = self.check_map_ctor(callee, args, expected, span) {
                return made;
            }
            // `f32::from_bits(u)` / `f64::from_bits(u)`: the float those bits
            // name. The qualifier's width is the answer's type.
            if let [qualifier, item] = callee.as_slice() {
                if item == "from_bits" && args.len() == 1 && type_args.is_empty() {
                    let float = match qualifier.as_str() {
                        "f32" => Some(busty_store::FloatTy::F32),
                        "f64" => Some(busty_store::FloatTy::F64),
                        _ => None,
                    };
                    if let Some(float) = float {
                        let int_ty = match float {
                            busty_store::FloatTy::F32 => IntTy::U32,
                            busty_store::FloatTy::F64 => IntTy::U64,
                        };
                        let value = self.check_expr(&args[0], Some(Ty::Int(int_ty)))?;
                        let value = self.coerce(span, Ty::Int(int_ty), value)?;
                        let expr = TExpr { ty: Ty::Float(float), span, kind: TExprKind::FloatFromBits { value: Box::new(value), float } };
                        let ty = self.expect(span, expr.ty, expected)?;
                        return Ok(TExpr { ty, ..expr });
                    }
                }
            }
            // `std::panic::catch_unwind(f)`: `Ok(f())` or `Err` on a panic. The
            // closure is checked with no parameters and its answer is `Ok`'s
            // payload; an `Ok` payload this build cannot lay out in a `Result`
            // is refused at the `Result` the call answers.
            if callee.len() >= 2
                && callee[callee.len() - 2] == "panic"
                && callee[callee.len() - 1] == "catch_unwind"
                && args.len() == 1
                && type_args.is_empty()
            {
                let f = match &args[0].kind {
                    ExprKind::Closure(payload) => {
                        let ClosureExpr { params, body, by_move, ret } = &**payload;
                        if !params.is_empty() {
                            self.diags.error(
                                Code::WRONG_ARG_COUNT,
                                span,
                                format!("this function takes 0 arguments but {} {} supplied", params.len(), if params.len() == 1 { "was" } else { "were" }),
                            );
                            return Err(());
                        }
                        let fresh = self.fresh_generic(span);
                        let hint = FnSig { params: Vec::new(), ret: fresh };
                        self.check_closure(args[0].span, params, body, *by_move, ret, Some(&hint))?
                    }
                    _ => self.check_expr(&args[0], None)?,
                };
                let Some(sig) = self.callable_sig(f.ty) else {
                    self.diags.error(Code::NOT_CALLABLE, span, format!("expected a closure, found `{}`", self.shown(f.ty)));
                    return Err(());
                };
                if !sig.params.is_empty() {
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this function takes 0 arguments but {} {} supplied", sig.params.len(), if sig.params.len() == 1 { "was" } else { "were" }),
                    );
                    return Err(());
                }
                let Some(prelude) = self.store.prelude else { return Err(()) };
                let payload = sig.ret;
                // The payload may still be an open integer/float variable the closure
        // body left unsettled (`|| 42` binds `payload` to an `IntVar` until a
        // later use settles it, and `is_ok()` settles nothing). Settle it the
        // way a `vec!` element settles: `IntVar` -> `i32`, `FloatVar` -> `f64`,
        // a `GenVar` that representative follows to a concrete type likewise.
        // Without this the `Result` instantiation below carries the open
        // variable into codegen, which refuses it. Settling mirrors what
        // rustc's integer fallback does at the use that never comes.
        let payload = {
            let rep = self.representative(payload);
            match rep {
                Ty::IntVar(_) => Ty::Int(IntTy::I32),
                Ty::FloatVar(_) => Ty::Float(FloatTy::F64),
                other => other,
            }
        };
        let out = if payload == Ty::Unit {
                    // A `()` payload: `Result<(), Box<dyn Any>>`'s `Ok(())` is the
                    // unit answer, and the error half is this build's unit too.
                    let Some(def) = self.res.instantiate(&mut *self.store, prelude.result, &[Ty::Unit, Ty::Unit]) else {
                        refusal(self.diags, span, "a `catch_unwind` whose `Result` did not close");
                        return Err(());
                    };
                    Ty::Adt(def)
                } else {
                    let Some(def) = self.res.instantiate(&mut *self.store, prelude.result, &[payload, Ty::Unit]) else {
                        refusal(self.diags, span, "a `catch_unwind` whose `Result` did not close");
                        return Err(());
                    };
                    Ty::Adt(def)
                };
                let ok = self.variant_index(prelude.result, "Ok").unwrap_or(0);
                let err = self.variant_index(prelude.result, "Err").unwrap_or(1);
                let expr = TExpr { ty: out, span, kind: TExprKind::CatchUnwind { f: Box::new(f), ok, err } };
                let ty = self.expect(span, expr.ty, expected)?;
                return Ok(TExpr { ty, ..expr });
            }
            // `BTreeMap::new()`, beside `HashMap::new()`.
            if let Some(made) = self.check_btree_ctor(callee, args, expected, span) {
                return made;
            }
            // `Box::new(x)` is the language's allocation, not a call to a declared
            // item: the type `Box` names is a pointee row, so its constructor is
            // recognised here rather than resolved as a path.
            if callee.len() == 2 && callee[0] == "Box" && callee[1] == "new" && type_args.is_empty() {
                let call = self.check_box_new(args, span, expected, *callee_span)?;
                let ty = self.expect(span, call.ty, expected)?;
                return Ok(TExpr { ty, ..call });
            }
            let call = self.check_call(callee, *callee_span, type_args, args, expected, span)?;
            let ty = self.expect(span, call.ty, expected)?;
            return Ok(TExpr { ty, ..call });
        }
        if let ExprKind::Closure(payload) = &expr.kind {
            let ClosureExpr { params, body, by_move, ret } = &**payload;
            // The signature a closure is checked against when one is known: a
            // `fn(..)` annotation, or the `Fn(..)` bound of the parameter it is
            // passed to.
            let hint = expected.and_then(|ty| self.expected_sig(ty));
            let call = self.check_closure(span, params, body, *by_move, ret, hint.as_ref())?;
            // A closure that captures nothing is the same shape as a function
            // pointer, which is the one coercion this build makes for it.
            let call = match (&hint, self.captures_nothing(call.ty)) {
                (Some(sig), true) => {
                    let ty = Ty::FnPtr(self.store.intern_fn_ptr(sig.clone()));
                    TExpr { ty, kind: TExprKind::CoerceFnPtr(Box::new(call)), span }
                }
                _ => call,
            };
            let ty = self.expect(span, call.ty, expected)?;
            return Ok(TExpr { ty, ..call });
        }
        if let ExprKind::MethodCall(payload) = &expr.kind {
            let MethodCallExpr { receiver, name, name_span, type_args, args } = &**payload;
            let call = self.check_method_call(receiver, name, *name_span, type_args, args, span, expected)?;
            let ty = self.expect(span, call.ty, expected)?;
            return Ok(TExpr { ty, ..call });
        }
        if let ExprKind::Match(payload) = &expr.kind {
            let MatchExpr { scrutinee, arms } = &**payload;
            let (ty, kind) = self.check_match(scrutinee, arms, span, expected)?;
            let ty = self.expect(span, ty, expected)?;
            return Ok(TExpr { ty, span, kind });
        }
        // A function item where a function pointer is expected is one coercion a
        // value of that type has, and it happens before the types are compared.
        if let (ExprKind::Path(_), Some(Ty::FnPtr(_))) = (&expr.kind, expected.map(|ty| self.representative(ty))) {
            if let Some(def) = match &expr.kind {
                ExprKind::Path(payload) => {
                    let PathExpr { segments, .. } = &**payload;
self.function_item_of(segments)
                },
                _ => None,
            } {
                let item = TExpr { ty: Ty::FnItem(def), span, kind: TExprKind::FnItem(def) };
                let ty = expected.expect("an expected type was just matched");
                return Ok(TExpr { ty, span, kind: TExprKind::CoerceFnPtr(Box::new(item)) });
            }
        }
        let (ty, kind) = match &expr.kind {
            ExprKind::Call(_) | ExprKind::Closure(_) | ExprKind::MethodCall(_) | ExprKind::Match(_) => {
                unreachable!("handled above")
            }
            // `unsafe { … }` is checked before this match: the block adds nothing
            // to the value. A `*` over a raw pointer or a reference to a number is
            // read there too, and every other `*` is the arm below.
            ExprKind::Unsafe(_) => unreachable!("handled above"),
            ExprKind::Int { value, suffix } => {
                let ty = match suffix {
                    Some(suffix) => Ty::Int(*suffix),
                    None => self.fresh_var(false),
                };
                (ty, TExprKind::Int(value.get()))
            }
            ExprKind::Float { value, suffix } => {
                let ty = match suffix {
                    Some(suffix) => Ty::Float(*suffix),
                    None => self.fresh_var(true),
                };
                (ty, TExprKind::Float(*value))
            }
            ExprKind::Bool(value) => (Ty::Bool, TExprKind::Bool(*value)),
            ExprKind::Char(value) => (Ty::Char, TExprKind::Char(*value)),
            ExprKind::Cast(payload) => {
                let CastExpr { value, ty: to_src } = &**payload;
{
                let value = self.check_expr(value, None)?;
                // A literal cast has no other evidence for its own type, so it
                // settles on rustc's fallback before the conversion is judged.
                let from = match self.representative(value.ty) {
                    Ty::IntVar(_) => {
                        self.unify(value.ty, Ty::Int(IntTy::I32));
                        Ty::Int(IntTy::I32)
                    }
                    Ty::FloatVar(_) => {
                        self.unify(value.ty, Ty::Float(FloatTy::F64));
                        Ty::Float(FloatTy::F64)
                    }
                    other => other,
                };
                let Some(to) = self.ty_of(to_src, span) else { return Err(()) };
                if !castable(from, to) {
                    // rustc names these two with E0606 rather than E0605: a cast
                    // that has no primitive target at all is E0605.
                    let (code, message) = match (from, to) {
                        (Ty::Bool, Ty::Float(_)) => (
                            Code::CAST_REF_TO_INT,
                            format!("casting `{}` as `{}` is invalid", self.shown(from), self.shown(to)),
                        ),
                        (Ty::PrimRef { .. }, Ty::Int(_)) => (
                            Code::CAST_REF_TO_INT,
                            format!(
                                "casting `{}` as `{}` is invalid: a reference goes to a pointer first (`&v as *const _ as {}`)",
                                self.shown(from),
                                self.shown(to),
                                self.shown(to)
                            ),
                        ),
                        _ => (
                            Code::INVALID_CAST,
                            format!("non-primitive cast: `{}` as `{}`", self.shown(from), self.shown(to)),
                        ),
                    };
                    self.diags.error(code, span, message);
                    return Err(());
                }
                (to, TExprKind::Cast { value: Box::new(value), to })
            }
            }
            ExprKind::DerefAssign { place, value } => {
                // `*b = v` over a box is a store one projection into the box's own
                // allocation, which is the place walk's write rather than a store
                // through a pointer value.
                if self.is_place(place) {
                    if let Ok((mut target, ty)) = self.check_place(place) {
                        let starred = self.representative(ty);
                        if let Ty::Box(id) = starred {
                            let Some(pointee) = self.store.pointee_of(id) else {
                                self.diags.error(
                                    Code::CANNOT_DEREF,
                                    span,
                                    "type annotations needed: this dereference names no pointee",
                                );
                                return Err(());
                            };
                            target.projections.push(TProjection::Deref);
                            let value = self.check_expr(value, Some(pointee))?;
                            return Ok(TExpr {
                                ty: Ty::Unit,
                                span,
                                kind: TExprKind::Assign { place: target, value: Box::new(value) },
                            });
                        }
                        // A smart pointer's word holds its value, so the store is
                        // one field step and then the dereference — and the binding
                        // has to be `mut`, exactly as `*g = v` does in rustc.
                        if let Some(pointee) = self.smart_pointer_argument(starred) {
                            self.check_place_can_write(&target, span, true)?;
                            target.projections.push(TProjection::Field(0));
                            target.projections.push(TProjection::Deref);
                            let value = self.check_expr(value, Some(pointee))?;
                            return Ok(TExpr {
                                ty: Ty::Unit,
                                span,
                                kind: TExprKind::Assign { place: target, value: Box::new(value) },
                            });
                        }
                    }
                }
                let ptr = self.check_expr(place, None)?;
                let (elem_ty, mutable) = match self.representative(ptr.ty) {
                    Ty::RawPtr { elem, mutable } => {
                        self.require_unsafe(span, "a write through a raw pointer")?;
                        (elem.ty(), mutable)
                    }
                    Ty::PrimRef { elem, mutable } => (elem.ty(), mutable),
                    // `*r = v` through a `&mut Struct`: the same store a field
                    // write is, one projection further in.
                    Ty::Ref { def, mutable } => (Ty::Adt(def), mutable),
                    other => {
                        // `*w = v` on a wrapper with a user `DerefMut`: rustc calls
                        // `deref_mut` and stores into the target, which this build
                        // lowers for method calls only. Naming it as a place write is
                        // the refusal master's place arm gives; `E0614` would name a
                        // type that cannot be dereferenced, which is a different
                        // mistake.
                        if self.res.deref_impl(other, true).is_some() || self.res.deref_impl(other, false).is_some() {
                            refusal(self.diags, span, "a write through a user `Deref`/`DerefMut` (`*w = v`)");
                            return Err(());
                        }
                        self.diags.error(
                            Code::INVALID_DEREF,
                            span,
                            format!("type `{}` cannot be dereferenced", self.shown(other)),
                        );
                        return Err(());
                    }
                };
                if !mutable {
                    self.diags.error(
                        Code::BORROW_AS_MUTABLE,
                        span,
                        "cannot assign through a shared reference or a `*const` pointer".to_owned(),
                    );
                    return Err(());
                }
                let value = self.check_expr(value, Some(elem_ty))?;
                let value = self.coerce(span, elem_ty, value)?;
                (Ty::Unit, TExprKind::DerefAssign { ptr: Box::new(ptr), value: Box::new(value) })
            }
            // A literal is a `&str`: the two words a `&[u8]` slice is, read as text.
            // `coerce` and `expect` both accept it where the bytes are wanted.
            ExprKind::Str(text) => (Ty::Str, TExprKind::Str(text.clone())),
            // `b"…"` is `&[u8; N]`: the bytes are an array value and the value is a
            // reference to a slot holding it, which is the same place a borrowed
            // literal gets (`&0`). `*b"…"` then reads the array through that
            // reference, and every surface that already knows a `&[u8; N]` — an
            // index, a length, a range — takes it as it is.
            ExprKind::ByteStr(bytes) => {
                let array = self.byte_string_value(bytes, span)?;
                let pointee = self.store.intern_pointee(array.ty);
                (Ty::RefTo { pointee, mutable: false }, TExprKind::TempRef { value: Box::new(array), mutable: false })
            }
            ExprKind::Unit => (Ty::Unit, TExprKind::Unit),
            // `<T as Trait>::N`: an associated constant named through the trait
            // that declares it, which is how a crate disambiguates one.
            ExprKind::QualifiedPath(payload) => {
                let QualifiedPathExpr { self_ty: inner, trait_path, name, .. } = &**payload;
{
                let base = self.ty_of(inner, span).ok_or(())?;
                // `<u8>::MAX`: no trait is named, so a primitive's own bound is
                // the value — the qualified spelling of `u8::MAX` above.
                if trait_path.is_empty() {
                    if let Ty::Int(int) = self.representative(base) {
                        let bound = match name.as_str() {
                            "MAX" => Some(int.max()),
                            "MIN" => Some(int.min()),
                            "BITS" => Some(int.bits() as i128),
                            _ => None,
                        };
                        if let Some(value) = bound {
                            let ty = match name.as_str() {
                                "BITS" => Ty::Int(IntTy::U32),
                                _ => Ty::Int(int),
                            };
                            let kind = match int {
                                IntTy::I128 if value < 0 && name == "MIN" => TExprKind::Unary(
                                    UnOp::Neg,
                                    Box::new(TExpr { ty, span, kind: TExprKind::Int(value) }),
                                ),
                                _ => TExprKind::Int(value),
                            };
                            let ty = self.expect(span, ty, expected)?;
                            return Ok(TExpr { ty, span, kind });
                        }
                    }
                }
                let Some(trait_def) = self.res.trait_path(self.store, self.module, &trait_path.join("::")) else {
                    self.diags.error(
                        Code::TRAIT_NOT_FOUND,
                        span,
                        format!("cannot find trait `{}` in this scope", trait_path.join("::")),
                    );
                    return Err(());
                };
                let written = format!("<{} as {}>::{name}", inner.spelling(), trait_path.join("::"));
                let found = match self.assoc_const_read(base, Some(trait_def), name, &written, span)? {
                    Some(found) => found,
                    None => {
                        self.diags.error(
                            Code::NO_METHOD,
                            span,
                            format!(
                                "no associated function or constant named `{name}` found for type `{}` in the current scope",
                                self.shown(base)
                            ),
                        );
                        return Err(());
                    }
                };
                (found.ty, found.kind)
            }
            }
            // `(a, b)`: each element checked against nothing in particular, then
            // the tuple type interned from what they settled on. `()` is its own
            // arm above, so the elements here are never empty.
            ExprKind::Tuple(elements) => {
                // The expected type decides what each element is where it names a
                // tuple of the same arity: `Split { parts: (n / 2, 7) }` has a
                // `u64` second element because the field is `(u128, u64)`.
                let wanted = expected.map(|ty| self.representative(ty));
                let wanted_members = match wanted {
                    Some(Ty::Tuple(index)) => self.store.tuple_of(index).map(|row| row.to_vec()),
                    _ => None,
                };
                let mut checked = Vec::with_capacity(elements.len());
                let mut members = Vec::with_capacity(elements.len());
                for (at, element) in elements.iter().enumerate() {
                    let hint = wanted_members.as_ref().and_then(|list| list.get(at)).copied();
                    let one = self.check_expr(element, hint)?;
                    members.push(self.representative(one.ty));
                    checked.push(one);
                }
                (Ty::Tuple(self.store.intern_tuple(&members)), TExprKind::Tuple(checked))
            }
            ExprKind::Path(payload) => {
                let PathExpr { segments, .. } = &**payload;
{
                // `None` is the built-in option's other constructor, and its
                // payload's type is the expected one's.
                if segments.len() == 1
                    && segments[0] == "None"
                    && self.res.lookup_value(self.store, self.module, "None").is_none()
                {
                    return self.check_none(expected, span);
                }
                if segments.len() > 1 {
                    // `tables::TABLE`: another module's constant, materialised for
                    // this body like a bare one.
                    if let Some(local) =
                        self.qualified_consts.iter().find(|(seen, _)| seen == segments).map(|(_, local)| *local)
                    {
                        return Ok(TExpr {
                            ty: self.locals[local as usize].ty,
                            span,
                            kind: TExprKind::Local(local),
                        });
                    }
                    // `u64::MAX` / `i8::MIN` / `usize::BITS`: a primitive's own
                    // bounds and width, which no item declares and every crate
                    // writes.
                    if let (2, Some(int), "MAX" | "MIN") =
                        (segments.len(), busty_store::IntTy::from_name(&segments[0]), segments[1].as_str())
                    {
                        let value = if segments[1] == "MAX" { int.max() } else { int.min() };
                        // `i128::MIN` is 2^127, which no positive `i128` literal
                        // holds: it is the negation the language spells with `-`,
                        // so it is built as one. Every other bound is a positive
                        // value (and `u128::MAX` is the negative bit pattern of its
                        // own type, which the unsigned range check accepts).
                        let kind = match int {
                            IntTy::I128 if value < 0 => TExprKind::Unary(
                                UnOp::Neg,
                                Box::new(TExpr { ty: Ty::Int(int), span, kind: TExprKind::Int(value) }),
                            ),
                            _ => TExprKind::Int(value),
                        };
                        return Ok(TExpr { ty: Ty::Int(int), span, kind });
                    }
                    if let (2, Some(int), "BITS") =
                        (segments.len(), busty_store::IntTy::from_name(&segments[0]), segments[1].as_str())
                    {
                        return Ok(TExpr {
                            ty: Ty::Int(busty_store::IntTy::U32),
                            span,
                            kind: TExprKind::Int(int.bits() as i128),
                        });
                    }
                    // `f64::NAN` / `f64::INFINITY` / `f64::NEG_INFINITY` (and the
                    // `f32` three): a primitive's own constants, spelled as
                    // values with the bits rustc gives them.
                    if let (2, Some(float), name) = (segments.len(), busty_store::FloatTy::from_name(&segments[0]), segments[1].as_str()) {
                        // Via `from_bits` of the constant's own bits: a `Float`
                        // literal carrying `inf`/`NaN` trips the finaliser's
                        // overflowing-literals lint, which is for written
                        // literals like `1e400`, not for named constants.
                        let bits = match (float, name) {
                            (busty_store::FloatTy::F32, "NAN") => f32::NAN.to_bits() as u32 as i128,
                            (busty_store::FloatTy::F32, "INFINITY") => f32::INFINITY.to_bits() as u32 as i128,
                            (busty_store::FloatTy::F32, "NEG_INFINITY") => f32::NEG_INFINITY.to_bits() as u32 as i128,
                            (_, "NAN") => f64::NAN.to_bits() as i128,
                            (_, "INFINITY") => f64::INFINITY.to_bits() as i128,
                            (_, "NEG_INFINITY") => f64::NEG_INFINITY.to_bits() as i128,
                            _ => i128::MIN,
                        };
                        if bits != i128::MIN {
                            let bits_expr = TExpr { ty: Ty::Int(busty_store::IntTy::U64), span, kind: TExprKind::Int(bits) };
                            return Ok(TExpr { ty: Ty::Float(float), span, kind: TExprKind::FloatFromBits { value: Box::new(bits_expr), float } });
                        }
                    }
                    // `Color::Red`: a unit variant. A variant with fields, or a
                    // method reached as a value, is not a value here. A path that
                    // qualifies a *module* (`m::f`) is a function item, which rustc
                    // accepts and this build has no function pointers for, so it is
                    // refused by name rather than read as a type.
                    let (name, qualifier) = segments.split_last().expect("a path has a segment");
                    let (def, name) = (qualifier.join("::"), name.clone());
                    // `Self::K`, `u8::K` and `I::K` are paths qualified by a type
                    // the body knows: the impl's own type (primitive or not), a
                    // primitive, or a generic parameter the instantiation has
                    // settled. `Point::K` names a type this crate declares.
                    let path_ty: Option<Ty> = if qualifier.len() == 1 && qualifier[0] == "Self" {
                        self.self_ty
                    } else if qualifier.len() == 1 {
                        self.param_ty(&qualifier[0])
                            .or_else(|| primitive_ty(&qualifier[0]))
                            .or_else(|| self.try_type_path(qualifier, span).map(Ty::Adt))
                    } else {
                        self.try_type_path(qualifier, span).map(Ty::Adt)
                    };
                    if path_ty.is_none() {
                        let written = segments.join("::");
                        if let Some(value) = self.try_value_path(segments, span) {
                            // A unit struct is a value under any spelling; a function
                            // item is a function pointer, which this build refuses by
                            // name. `m::S` and `S` therefore answer the same thing.
                            if self.res.adt(value).is_none() && self.res.sig(value).is_some() {
                                // `m::helper` as a value: the function itself, unless it
                                // is generic — one address cannot stand for every
                                // instantiation.
                                if !self.res.params(value).is_empty() {
                                    refusal(self.diags, span, &format!("a generic function used as a value (`{}`)", segments.join("::")));
                                    return Err(());
                                }
                                return Ok(TExpr { ty: Ty::FnItem(value), span, kind: TExprKind::FnItem(value) });
                            }
                            if let Some(adt) = self.res.adt(value) {
                                let unit = adt.kind == AdtKind::Struct
                                    && adt
                                        .variants
                                        .first()
                                        .is_some_and(|variant| variant.fields.is_empty() && !variant.tuple && !variant.named);
                                if unit {
                                    let ty = Ty::Adt(value);
                                    let kind = TExprKind::Struct { def: value, variant: Some(0), inst: Vec::new(), fields: Vec::new() };
                                    return Ok(TExpr { ty, span, kind });
                                }
                            }
                            refusal(self.diags, span, &format!("using `{written}` as a value (a function pointer)"));
                            return Err(());
                        }
                        // A tuple struct's constructor is a function item too, and the
                        // resolver names it in the type namespace only, so the
                        // qualified spelling refuses the way the bare one does.
                        let ctor = self
                            .res
                            .item_path(self.store, self.module, segments, false, Namespace::Type, span)
                            .ok()
                            .filter(|def| {
                                self.res.adt(*def).is_some_and(|adt| {
                                    adt.kind == AdtKind::Struct
                                        && adt.variants.first().is_some_and(|variant| variant.tuple)
                                })
                            });
                        if ctor.is_some() {
                            refusal(self.diags, span, &format!("using `{written}` as a value (a function pointer)"));
                            return Err(());
                        }
                        // Nothing at all: the qualifier's own error is the one to
                        // print, with the code the resolver gave it.
                        self.type_path_of(qualifier, span);
                        return Err(());
                    }
                    let Some(path_ty) = path_ty else {
                        return Err(());
                    };
                    let adt_def = match path_ty {
                        Ty::Adt(def) => Some(def),
                        _ => None,
                    };
                    let variant = adt_def.and_then(|adt_def| self.variant_of(adt_def, &name));
                    let Some(variant) = variant else {
                        // An associated constant is a value: `Point::N` is the
                        // folded initialiser, at the constant's own type.
                        if let Some(found) = self.assoc_const_read(path_ty, None, &name, &format!("{def}::{name}"), span)? {
                            return Ok(found);
                        }
                        // `Point::new` used as a value is a function pointer.
                        if self.res.any_named(path_ty, &name) {
                            refusal(self.diags, span, &format!("using `{def}::{name}` as a value (a function pointer)"));
                            return Err(());
                        }
                        if adt_def.is_some() {
                            self.diags.error(
                                Code::NO_METHOD,
                                span,
                                format!("cannot find variant `{name}` in {}", self.res.type_kind_name(path_ty)),
                            );
                        } else {
                            self.diags.error(
                                Code::NO_METHOD,
                                span,
                                format!(
                                    "no associated function or constant named `{name}` found for type `{}` in the current scope",
                                    self.shown(path_ty)
                                ),
                            );
                        }
                        return Err(());
                    };
                    let Some(adt_def) = adt_def else { unreachable!("a variant names a struct or enum") };
                    // A generic enum's unit variant says nothing about its
                    // arguments, so one open generic per parameter is what the
                    // expected type or the fallback settles.
                    let params = self.res.params(adt_def).len();
                    let mut inst: Vec<Ty> = match expected.map(|ty| self.decompose(self.representative(ty))) {
                        Some(Some((want, args))) if want == adt_def && args.len() == params => args,
                        _ => (0..params).map(|_| self.fresh_generic(span)).collect(),
                    };
                    if inst.len() != params {
                        inst = (0..params).map(|_| self.fresh_generic(span)).collect();
                    }
                    let Some(fields) = self.variant_field_tys(adt_def, &inst, variant) else { return Err(()) };
                    // `E::A` is a value only when `A` was declared without
                    // parentheses; `A()` is a constructor with zero fields, which is
                    // a function item.
                    let declared = self.res.adt(adt_def).and_then(|adt| adt.variants.get(variant as usize)).cloned();
                    let tuple = declared.as_ref().is_some_and(|variant| variant.tuple);
                    if declared.as_ref().is_some_and(|variant| variant.named) {
                        self.diags.error(
                            Code::STRUCT_VARIANT,
                            span,
                            format!("expected value, found struct variant `{def}::{name}`"),
                        );
                        return Err(());
                    }
                    if !fields.is_empty() || tuple {
                        refusal(
                            self.diags,
                            span,
                            &format!("a variant constructor used as a value (`{def}::{name}`, a function pointer)"),
                        );
                        return Err(());
                    }
                    (self.res.app(adt_def, inst.clone()), TExprKind::Struct { def: adt_def, inst, variant: Some(variant), fields: Vec::new() })
                } else {
                    let name = segments.first().cloned().unwrap_or_default();
                    if let Some(local) = self.lookup_local(&name) {
                        self.move_out(local, span)?;
                        // A name this body declares may still be a capture: the
                        // local stands for a field of the environment, and the read
                        // goes through it.
                        match self.capture_of(local) {
                            Some(access) => {
                                let place = self.capture_place(access);
                                (self.locals[local as usize].ty, TExprKind::Read { place })
                            }
                            None => (self.locals[local as usize].ty, TExprKind::Local(local)),
                        }
                    } else if let Some((variant_enum, variant)) = self.glob_variant_of(&name) {
                        // A variant a glob brought into scope: `use a::E::*;` makes
                        // a bare `V` a value of `E`, under the same rules the
                        // qualified spelling follows.
                        let Some(adt) = self.res.adt(variant_enum) else { return Err(()) };
                        let declared = adt.variants.get(variant as usize).cloned();
                        if declared.as_ref().is_some_and(|variant| variant.named) {
                            self.diags.error(
                                Code::STRUCT_VARIANT,
                                span,
                                format!("expected value, found struct variant `{name}`"),
                            );
                            return Err(());
                        }
                        let tuple = declared.as_ref().is_some_and(|variant| variant.tuple);
                        if tuple || declared.as_ref().is_some_and(|variant| !variant.fields.is_empty()) {
                            refusal(
                                self.diags,
                                span,
                                &format!("a variant constructor used as a value (`{name}`, a function pointer)"),
                            );
                            return Err(());
                        }
                        (Ty::Adt(variant_enum), TExprKind::Struct { def: variant_enum, inst: Vec::new(), variant: Some(variant), fields: Vec::new() })
                    } else if let Some(adt_def) = self.lookup_type(&name) {
                        // A unit struct is a value; a tuple struct and an enum are
                        // types, and rustc refuses them in value position.
                        let Some(adt) = self.res.adt(adt_def) else { return Err(()) };
                        // The kind decides first: an enum has no value name at all,
                        // whatever its variants are — and an enum with no variants
                        // has no first one to read a shape from.
                        if adt.kind == AdtKind::Enum {
                            self.diags.error(
                                Code::EXPECTED_VALUE_FOUND_ENUM,
                                span,
                                format!("expected value, found enum `{name}`"),
                            );
                            return Err(());
                        }
                        let unit = adt
                            .variants
                            .first()
                            .is_some_and(|variant| variant.fields.is_empty() && !variant.tuple);
                        if !unit {
                            refusal(
                                self.diags,
                                span,
                                &format!("using `{name}` as a value (a function pointer)"),
                            );
                            return Err(());
                        }
                        (Ty::Adt(adt_def), TExprKind::Struct { def: adt_def, inst: Vec::new(), variant: None, fields: Vec::new() })
                    } else if let Some(def) = self
                        .lookup_value(&name)
                        .filter(|def| self.res.sig(*def).is_some())
                        .filter(|def| {
                            let generic = !self.res.params(*def).is_empty();
                            if generic {
                                refusal(
                                    self.diags,
                                    span,
                                    &format!("a generic function used as a value (`{name}`)"),
                                );
                                self.suppressed = true;
                            }
                            !generic
                        })
                    {
                        // `let f = helper;` — a function item used as a value. Its
                        // type is the function's own and its value is its address.
                        (Ty::FnItem(def), TExprKind::FnItem(def))
                    } else if let Some(value) = self.const_param_value(&name) {
                        // `N` as a value: the instantiation's own constant, of the
                        // type the parameter declared (`usize` for a length,
                        // `u64` for `AArch64Mem<const VALUE: u64>`).
                        let declared = self
                            .res
                            .params(self.param_owner)
                            .iter()
                            .find(|param| param.name == name && param.is_const)
                            .and_then(|param| param.const_ty)
                            .unwrap_or(Ty::Int(IntTy::Usize));
                        (declared, TExprKind::Int(value as i128))
                    } else if let Some(item) = self
                        .lookup_value(&name)
                        .and_then(|def| self.res.value_item(def))
                        .map(|item| (item.def, item.module, item.ty, item.value.clone()))
                    {
                        // A module-level `const`/`static`: its initialiser is
                        // checked here, in the constant's own module and at the
                        // type it declared, and the read is that value.
                        let (def, module, ty, value) = item;
                        let checked = self.check_const(def, module, ty, &value, span)?;
                        (checked.ty, checked.kind)
                    } else {
                        let local = self.local_of(&name, span)?;
                        self.move_out(local, span)?;
                        let ty = self.locals[local as usize].ty;
                        match self.capture_of(local) {
                            // A capture lives in this closure's environment: reading
                            // it reads that field.
                            Some(access) => {
                                let place = self.capture_place(access);
                                (ty, TExprKind::Read { place })
                            }
                            None => (ty, TExprKind::Local(local)),
                        }
                    }
                }
            }
            }
            ExprKind::Field(payload) => {
                let FieldExpr { base, field, field_span } = &**payload;
{
                if self.is_place(expr) {
                    let (place, ty) = self.check_place(expr)?;
                    // Reading a field whose type owns something is a *partial
                    // move* in rustc: the parent's glue must not release it a
                    // second time. This build copies a field out of a place and
                    // has no per-field move state, so the one case where the copy
                    // would be released twice is refused by name rather than
                    // lowered into a double free.
                    if !place.projections.is_empty() && self.owns_a_droppable(ty) {
                        refusal(
                            self.diags,
                            span,
                            &format!("moving a field out of a struct (`{}`)", field_text(base, field)),
                        );
                        return Err(());
                    }
                    (ty, TExprKind::Read { place })
                } else {
                    // A field of a temporary: rustc allows `P { x: 1 }.x`, so the
                    // base's value is read once and the field out of that.
                    let read_text = field_text(base, field);
                    let base = self.check_expr(base, None)?;
                    let base_ty = self.representative(base.ty);
                    let (base_ty, deref) = match self.pattern_pointee(base_ty) {
                        Some(pointee) => (pointee, true),
                        None => match base_ty {
                            Ty::Box(id) => match self.store.pointee_of(id) {
                                Some(pointee) => (pointee, true),
                                None => (Ty::Unit, false),
                            },
                            // `(&pair).0`: a tuple behind a reference, read
                            // through a temporary rather than a place.
                            Ty::RefTo { pointee, .. } => match self.store.pointee_of(pointee) {
                                Some(pointee) => (pointee, true),
                                None => (base_ty, false),
                            },
                            other => (other, false),
                        },
                    };
                    let (index, ty) = self.field_of(base_ty, field, *field_span)?;
                    // The base is a temporary, so the copy is the same partial
                    // move the place case refuses: rustc's `W { n: N { .. } }.n`
                    // is E0509 and a `Box` field here would be freed twice (once
                    // by this read's copy, once by the base's glue).
                    if self.owns_a_droppable(ty) {
                        refusal(
                            self.diags,
                            span,
                            &format!("moving a field out of a temporary (`{read_text}`)"),
                        );
                        return Err(());
                    }
                    (ty, TExprKind::ReadField { base: Box::new(base), deref, index })
                }
            }
            }
            ExprKind::Ref { mutable, inner } => {
                // `&a[i..j]` is a subslice, not a borrow of a place: the range is
                // what makes it one, and it is checked against the base's length
                // when the program runs.
                if let ExprKind::Index { base, index } = &inner.kind {
                    if matches!(index.kind, ExprKind::Range { .. }) {
                        let subslice = self.check_slice_range(base, index, *mutable, span)?;
                        // As above: a subslice is a coercion site too.
                        let ty = self.expect(span, subslice.ty, expected)?;
                        return Ok(TExpr { ty, ..subslice });
                    }
                }
                // `&a[i]`: an indexed place is a place, but no projection chain
                // names it — the index is a runtime value — so the borrow is
                // its own shape, bounds checked exactly as an index read is.
                if let ExprKind::Index { base, index } = &inner.kind {
                    if !matches!(index.kind, ExprKind::Range { .. }) && self.is_place(base) {
                        let (place, elem) = self.check_index_base(base, span)?;
                        if *mutable {
                            self.check_place_can_write(&place, inner.span, false)?;
                        }
                        let index = self.check_expr(index, Some(Ty::Int(IntTy::Usize)))?;
                        let elem_ty = self.representative(elem.ty());
                        let borrowed = match elem_ty {
                            Ty::Adt(def) => {
                                if self.res.layout(def).is_some_and(|layout| layout.is_zst()) {
                                    refusal(
                                        self.diags,
                                        span,
                                        &format!("a reference to the zero-sized type `{}`", self.shown(elem_ty)),
                                    );
                                    return Err(());
                                }
                                Ty::Ref { def, mutable: *mutable }
                            }
                            Ty::App(app) => Ty::AppRef { app, mutable: *mutable },
                            other => match ElemTy::of(other) {
                                Some(elem) if !elem.is_open() => Ty::PrimRef { elem, mutable: *mutable },
                                _ => {
                                    refusal(
                                        self.diags,
                                        span,
                                        &format!("a reference to `{}` (a reference here is to a struct, an enum, or a number)", self.shown(other)),
                                    );
                                    return Err(());
                                }
                            },
                        };
                        let ty = self.expect(span, borrowed, expected)?;
                        return Ok(TExpr {
                            ty,
                            span,
                            kind: TExprKind::IndexRef { base: place, index: Box::new(index), mutable: *mutable },
                        });
                    }
                }
                // `&*p` over a fat pointer (`&*(s as *const [u8])`, `&*p` for
                // `p: *const [u8]`): a slice's or a string's pair of words is
                // its own pointee, so the borrow is the pointer value itself
                // and no place is named. A dereference of a thin pointer keeps
                // the place walk below — it names storage, which this arm's
                // identity does not.
                if let ExprKind::Unary(UnOp::Deref, pointed) = &inner.kind {
                    let value = if self.is_place(pointed) {
                        match self.check_place(pointed) {
                            Ok((place, ty)) => Some((TExpr { ty, span: inner.span, kind: TExprKind::Read { place } }, ty)),
                            Err(()) => None,
                        }
                    } else {
                        match self.check_expr(pointed, None) {
                            Ok(value) => Some((value.clone(), value.ty)),
                            Err(()) => None,
                        }
                    };
                    if let Some((value, pointed_ty)) = value {
                        match self.representative(pointed_ty) {
                            Ty::Slice { elem, .. } => {
                                let borrowed = Ty::Slice { elem, mutable: *mutable };
                                let ty = self.expect(span, borrowed, expected)?;
                                return Ok(TExpr { ty, span, kind: TExprKind::Cast { value: Box::new(value), to: borrowed } });
                            }
                            Ty::Str => {
                                let ty = self.expect(span, Ty::Str, expected)?;
                                return Ok(TExpr { ty, span, kind: TExprKind::Cast { value: Box::new(value), to: Ty::Str } });
                            }
                            _ => {}
                        }
                    }
                }
                // A borrow needs a place: rustc extends a temporary's life for
                // `&make()`, and that rule is part of the borrow checker this build
                // does not have, so the shape is refused by name.
                if !self.is_place(inner) {
                    // `&0`, `&C { … }`, `&make()`: rustc materialises the value in
                    // a temporary and borrows that. This build gives the value
                    // one slot of its own and borrows the slot — the same shape
                    // a literal already took. The widening is confined to where
                    // a temporary's life is the enclosing call (`temp_ref_ok`, a
                    // call or method argument) plus the literals that always
                    // took a slot, because a slot copy silently swallows a write
                    // that rustc would land in the temporary the statement owns,
                    // and the slot is never dropped. A read
                    // *through* something (`&*p`, `&t.field`, `&a[i]` over a
                    // temporary base) is never widened: borrowing the copy a
                    // read makes out of a temporary is a different place from
                    // the one rustc names, and for an owning field it would
                    // borrow freed words. A value with no reference spelling
                    // here (a `String`, a vector, a slice) is still refused by
                    // name. The slot is never dropped, so a temporary that owns
                    // a heap value leaks it where rustc would free it at the
                    // statement's end; the borrow itself reads the right value.
                    let through_read = matches!(
                        inner.kind,
                        ExprKind::Unary(UnOp::Deref, _)
                            | ExprKind::Field(_)
                            | ExprKind::Index { .. }
                    );
                    // A shared borrow widens in an argument position (where the
                    // temporary's life is the enclosing call, `temp_ref_ok`) for
                    // any spellable temporary, and anywhere for a literal —
                    // the shape that already took a slot before widening. A
                    // `let r = &make();` outside an argument keeps the refusal
                    // the refusal corpus pins: the slot is never dropped, so
                    // the widened shape is only sound where the call consumes
                    // the borrow before the statement ends.
                    let literal = matches!(
                        inner.kind,
                        ExprKind::Int { .. }
                            | ExprKind::Float { .. }
                            | ExprKind::Bool(_)
                            | ExprKind::Char(_)
                            | ExprKind::Str(_)
                            | ExprKind::ByteStr(_)
                            | ExprKind::Unit
                    );
                    let call_borrow = matches!(inner.kind, ExprKind::Call(_) | ExprKind::MethodCall(_))
                        && expected.is_some_and(|e| matches!(self.representative(e), Ty::Ref { .. } | Ty::AppRef { .. } | Ty::Dyn { .. } | Ty::RefTo { .. } | Ty::PrimRef { .. }));
                    if (self.temp_ref_ok || (!*mutable && literal) || matches!(inner.kind, ExprKind::StructLit { .. }) || call_borrow) && !through_read {
                        // The expected reference's pointee settles an unsuffixed
                        // literal (`unwrap_or(&0)` against `&i64`): checked with
                        // no expectation it stays an open variable and has no
                        // closed element spelling to borrow.
                        let pointee_hint = expected.map(|want| self.representative(want)).and_then(|want| match want {
                            Ty::Ref { def, .. } => Some(Ty::Adt(def)),
                            Ty::AppRef { app, .. } => Some(Ty::App(app)),
                            Ty::RefTo { pointee, .. } => self.store.pointee_of(pointee),
                            Ty::PrimRef { elem, .. } => Some(elem.ty()),
                            Ty::OptRef { elem, .. } => Some(elem.ty()),
                            Ty::RawPtr { elem, .. } => Some(elem.ty()),
                            _ => None,
                        });
                        let value = self.check_expr(inner, pointee_hint)?;
                        let referent = self.representative(value.ty);
                        let borrowed = match referent {
                            Ty::Adt(def) => {
                                if self.res.layout(def).is_some_and(|layout| layout.is_zst()) {
                                    refusal(
                                        self.diags,
                                        span,
                                        &format!("a reference to the zero-sized type `{}`", self.shown(referent)),
                                    );
                                    return Err(());
                                }
                                Some(Ty::Ref { def, mutable: *mutable })
                            }
                            Ty::App(app) => Some(Ty::AppRef { app, mutable: *mutable }),
                            Ty::Option { .. } => Some(Ty::RefTo {
                                pointee: self.store.intern_pointee(referent),
                                mutable: *mutable,
                            }),
                            other => match ElemTy::of(other) {
                                Some(elem) if !elem.is_open() => Some(Ty::PrimRef { elem, mutable: *mutable }),
                                _ => None,
                            },
                        };
                        let Some(borrowed) = borrowed else {
                            refusal(
                                self.diags,
                                span,
                                &format!("a reference to `{}` (a reference here is to a struct, an enum, or a number)", self.shown(referent)),
                            );
                            return Err(());
                        };
                        // A raw pointer expected (`f(&x)` for `p: *const u8`)
                        // takes the borrow's own word: the slot's address is the
                        // pointer, so the type renames without a conversion.
                        let ty = match (borrowed, expected.map(|want| self.representative(want))) {
                            (Ty::PrimRef { elem: got, .. }, Some(Ty::RawPtr { elem: want, mutable: _ })) if got == want => {
                                expected.expect("guarded")
                            }
                            _ => self.expect(span, borrowed, expected)?,
                        };

                        return Ok(TExpr {
                            ty,
                            span,
                            kind: TExprKind::TempRef { value: Box::new(value), mutable: *mutable },
                        });
                    }
                    let what = match &inner.kind {
                        ExprKind::Index { index, .. } if !matches!(index.kind, ExprKind::Range { .. }) => {
                            "a borrow of an indexed place (`&a[i]`, `&mut a[i]`)"
                        }
                        _ => "a borrow of a temporary (the temporary-lifetime rule)",
                    };
                    refusal(self.diags, span, what);
                    return Err(());
                }
                let (place, ty) = self.check_place(inner)?;
                let referent = self.representative(ty);
                // A borrow where a raw pointer to the referent is wanted
                // (`read_at(&x)` for `p: *const u8`, `&buf[0]` for `*mut T`):
                // the place's address is the pointer, so the borrow carries
                // the expected type directly.
                if let Some(want @ Ty::RawPtr { elem: want_elem, mutable: want_mut }) =
                    expected.map(|want| self.representative(want))
                {
                    if want_mut == *mutable && ElemTy::of(referent) == Some(want_elem) {
                        return Ok(TExpr {
                            ty: want,
                            span,
                            kind: TExprKind::Borrow { place, mutable: *mutable },
                        });
                    }
                }
                // A borrow whose expected type is a reference to this very place
                // keeps the reference: `f(&mut v)` where `f` takes `&mut Vec<T>` is
                // `&mut Vec<T>`, not the `&mut [T]` a bare `&mut v` coerces to. The
                // container arms below are the coercions, and a coercion that loses
                // the referent cannot be undone at the call.
                if let Some(Ty::RefTo { pointee: wants, mutable: wants_mut }) = expected.map(|wants| self.representative(wants)) {
                    if wants_mut == *mutable && self.store.pointee_of(wants) == Some(referent) {
                        if *mutable {
                            self.check_place_can_write(&place, inner.span, false)?;
                        }
                        return Ok(TExpr {
                            ty: Ty::RefTo { pointee: self.store.intern_pointee(referent), mutable: *mutable },
                            span,
                            kind: TExprKind::Borrow { place, mutable: *mutable },
                        });
                    }
                }
                let borrowed = match referent {
                    Ty::Adt(def) => Ty::Ref { def, mutable: *mutable },
                    // `&arr` / `&mut arr` is a slice: the borrow carries the
                    // array's address and the length its type fixed.
                    Ty::Array { elem, len } => {
                        // The borrow is the one shape here that returns early, so it
                        // owes what the shapes below it get from the code after the
                        // match: the write check a `&mut` needs (an immutable
                        // binding, a field of one and a field behind `&self` are all
                        // rustc's E0596), and the expected type — without it an
                        // argument's `&arr` left a `T` at the call site open, so
                        // `id(&arr)` typed as `{generic}` at its use.
                        if *mutable {
                            self.check_place_can_write(&place, inner.span, false)?;
                        }
                        let ty = self.expect(span, Ty::Slice { elem, mutable: *mutable }, expected)?;
                        return Ok(TExpr {
                            ty,
                            span,
                            kind: TExprKind::MakeSlice { place, mutable: *mutable, elem, len },
                        });
                    }
                    // `&v` is a slice too, and its length is the vector's own:
                    // the fat pointer is built from the vector's words when the
                    // program runs, so nothing here fixes a length.
                    Ty::Vec { elem } => {
                        if *mutable {
                            self.check_place_can_write(&place, inner.span, false)?;
                        }
                        let ty = self.expect(span, Ty::Slice { elem, mutable: *mutable }, expected)?;
                        return Ok(TExpr {
                            ty,
                            span,
                            kind: TExprKind::MakeSlice { place, mutable: *mutable, elem, len: 0 },
                        });
                    }
                    // `&s` on a `String`: rustc's type is `&String`, and the
                    // places that name it are its `Deref` target — a `&str`. This
                    // build has no reference to a built-in string type, so the
                    // borrow is read as the view, which is what every caller does
                    // with one. A `&mut String` would be a place behind a pointer
                    // and is refused by name rather than given a write it cannot
                    // carry.
                    Ty::String => {
                        if *mutable {
                            refusal(
                                self.diags,
                                span,
                                "a `&mut String` (this build has no reference to a `String`; `as_str` reads one)",
                            );
                            return Err(());
                        }
                        let ty = self.expect(span, Ty::Str, expected)?;
                        return Ok(TExpr { ty, span, kind: TExprKind::StringView { base: place, bytes: false } });
                    }
                    // A place whose instantiation is still open: the borrow's type
                    // is settled when the body is finalised and the arguments are
                    // known, which is why it is carried as an applied reference.
                    Ty::App(app) => Ty::AppRef { app, mutable: *mutable },
                    // `&o` on an `Option<T>`: rustc's type is `&Option<T>`, and the
                    // option's layout is known, so the borrow is one word over it —
                    // a `Ty::RefTo` whose pointee row names the option. It is what a
                    // `match` or `if let` reads its pattern through.
                    Ty::Option { .. } => Ty::RefTo {
                        pointee: self.store.intern_pointee(referent),
                        mutable: *mutable,
                    },
                    // `&s.v` where `v` is a number: the address of the field,
                    // which is the same pointer the layout already gives it.
                    other => match ElemTy::of(other) {
                        Some(elem) if !elem.is_open() => Ty::PrimRef { elem, mutable: *mutable },
                        _ => {
                            refusal(
                                self.diags,
                                span,
                                &format!("a reference to `{}` (a reference here is to a struct, an enum, or a number)", self.shown(other)),
                            );
                            return Err(());
                        }
                    },
                };
                if matches!(borrowed_pointee(borrowed), Some(def) if self.res.layout(def).is_some_and(|layout| layout.is_zst())) {
                    refusal(
                        self.diags,
                        span,
                        &format!("a reference to the zero-sized type `{}`", self.shown(ty)),
                    );
                    return Err(());
                }
                if *mutable {
                    self.check_place_can_write(&place, inner.span, false)?;
                }
                (borrowed, TExprKind::Borrow { place, mutable: *mutable })
            }
            ExprKind::Range { .. } => {
                refusal(
                    self.diags,
                    span,
                    "a range used as a value (a range is read by a `for` loop and by an index, and this build has no range type)",
                );
                return Err(());
            }
            ExprKind::Array { elements } => self.check_array_literal(elements, expected, span)?,
            ExprKind::VecLit { elements, repeat } => self.check_vec_lit(elements, repeat.as_deref(), expected, span)?,
            ExprKind::Repeat { value, len, len_span } => {
                let count = match &len.kind {
                    ExprKind::Int { value: count, suffix: None } => count.get(),
                    // `[v; Self::N]`, `[v; Prim::N]`, `[v; I::N]`: a length the
                    // impls settle, read exactly as an array type's is.
                    ExprKind::Path(payload) if payload.segments.len() == 2 => {
                        let segments = &payload.segments;
                        let (head, name) = (&segments[0], &segments[1]);
                        // A parameter's constant is refused at the definition, as
                        // rustc refuses it, whatever the instantiation would make
                        // of it.
                        if head != "Self" && self.names_type_param(head) {
                            refusal(
                                self.diags,
                                *len_span,
                                &format!("a repeat length that reads the associated constant `{name}` of a generic parameter (`[_; {head}::{name}]`): a generic parameter may not be used in a const operation"),
                            );
                            return Err(());
                        }
                        // `limits::MAX` names a module-level constant, the same one
                        // an array type's length reads through the same folder.
                        let from_module = if head != "Self" && self.res.lookup_module(self.store, self.module, head).is_some() {
                            Some(busty_resolve::array_len_segments(self.store, self.res, self.module, segments))
                        } else {
                            None
                        };
                        if let Some(folded) = from_module {
                            match folded {
                                busty_resolve::LenFold::Value(value) => value as i128,
                                busty_resolve::LenFold::Refused(reason) => {
                                    refusal(
                                        self.diags,
                                        *len_span,
                                        &format!(
                                            "a repeat length that is not an integer this build folds (`{}`; {reason})",
                                            segments.join("::")
                                        ),
                                    );
                                    return Err(());
                                }
                                busty_resolve::LenFold::Waiting => {
                                    refusal(self.diags, *len_span, "a repeat length that names a `const` with no value this build reads");
                                    return Err(());
                                }
                            }
                        } else {
                            self.repeat_assoc_len(head, name, segments, *len_span)?
                        }
                    }
                    // `[v; N]` where `N` is a const parameter of the enclosing item:
                    // the length is the one the instantiation supplied, which is
                    // known where the body is checked and is no longer a template's
                    // question.
                    ExprKind::Path(payload) if payload.segments.len() == 1 && self.const_param_value(&payload.segments[0]).is_some() => {
                        self.const_param_value(&payload.segments[0]).expect("guarded above") as i128
                    }
                    // Any other constant expression — `[x; N]` for a module-level
                    // `const`, `[v; 2 * 3]`, `[v; BITS / 8]` — folds by the folder an
                    // array type's length uses, in the module the body was written in.
                    _ => match busty_resolve::array_len_value(self.store, self.res, self.module, len) {
                        busty_resolve::LenFold::Value(value) => value as i128,
                        busty_resolve::LenFold::Refused(reason) => {
                            let written = busty_syntax::ArrayLen::Expr(len.clone()).describe();
                            refusal(
                                self.diags,
                                *len_span,
                                &format!("a repeat length that is not an integer this build folds (`{written}`; {reason})"),
                            );
                            return Err(());
                        }
                        busty_resolve::LenFold::Waiting => {
                            refusal(self.diags, *len_span, "a repeat length that names a `const` with no value this build reads");
                            return Err(());
                        }
                    },
                };
                if count < 0 {
                    refusal(self.diags, *len_span, "a repeat length that is negative");
                    return Err(());
                }
                // A length folds as an `i128`, and a `usize` is narrower: `as` would
                // truncate `18446744073709551617` to 1 and build a one-element array
                // where rustc says the literal is out of range.
                let Ok(count) = u64::try_from(count) else {
                    refusal(self.diags, *len_span, "a repeat length that does not fit a `usize`");
                    return Err(());
                };
                // A repeat's count is a length the backend fills in a loop, not a
                // list it lays out an element at a time, so it is held to its own
                // bound rather than to the one a written length is.
                if !self.array_len_ok(
                    count,
                    busty_store::MAX_REPEAT_LEN,
                    *len_span,
                    "a repeat",
                    "the most this backend fills, one value per element",
                ) {
                    return Err(());
                }
                let element = match expected.map(|ty| self.representative(ty)) {
                    Some(Ty::Array { elem, .. }) => Some(elem.ty()),
                    _ => None,
                };
                let value = self.check_expr(value, element)?;
                // The element type stays open here: `[0; 4]`'s `0` is an
                // integer variable until a later use settles it (`buf[i]`
                // settles it to `usize` through the index, `x * 3` to the
                // arithmetic's type). Settling it to a default `i32` now —
                // as `vec!` must, having no later use before the value is
                // consumed — would bind that variable early and refuse the
                // `usize` the index wants.
                let Some(elem) = self.element_of(value.ty) else {
                    let what = self.element_refusal(value.ty);
                    refusal(self.diags, span, what);
                    return Err(());
                };
                // What the repeat costs is its bytes, not its count: the backend
                // frames an array value at a multiple of its own size in one `i32`
                // frame, so the ceiling that keeps that arithmetic sound is
                // `count * size_of(elem)` — checked here, where the element type is
                // finally known, and refused by name rather than framed and wrapped.
                let element_bytes = busty_store::size_of(elem.ty(), &self.res.layouts, &self.store.tuples);
                let bytes = count.saturating_mul(element_bytes);
                if bytes > busty_store::MAX_REPEAT_BYTES {
                    refusal(
                        self.diags,
                        span,
                        &format!(
                            "a repeat of {bytes} bytes ({count} elements of {element_bytes} bytes, more than the {} this backend frames)",
                            busty_store::MAX_REPEAT_BYTES
                        ),
                    );
                    return Err(());
                }
                // `[v; N]` needs `Copy`, and a struct's copy is a whole store per
                // element, which the backend emits: only a type that is not `Copy`
                // is refused, and that is rustc's own `E0277`.
                if let ElemTy::Adt(def) = elem {
                    if !self.res.is_copy(Ty::Adt(def)) {
                        let name = self.shown(elem.ty());
                        self.diags.error(
                            Code::TRAIT_NOT_IMPLEMENTED,
                            span,
                            format!("the trait bound `{name}: Copy` is not satisfied: a repeat expression copies its value"),
                        );
                        return Err(());
                    }
                }
                (Ty::Array { elem, len: count }, TExprKind::Repeat { value: Box::new(value), len: count })
            }
            ExprKind::Index { base, index } => {
                if matches!(index.kind, ExprKind::Range { .. }) {
                    refusal(
                        self.diags,
                        span,
                        "a slice that is not borrowed (`a[1..3]`): borrow it (`&a[1..3]`), because a bare slice has no size",
                    );
                    return Err(());
                }
                let (base, elem) = self.check_index_base(base, span)?;
                // Reading an element that owns something out of an array is a
                // partial move of the array in rustc; this build copies the
                // element and would release it twice, so the shape is refused by
                // name — the same rule as a field read of an owning value.
                if self.owns_a_droppable(elem.ty()) {
                    refusal(self.diags, span, "reading an element that owns something out of an array (`a[0]`)");
                    return Err(());
                }
                let index = self.check_expr(index, Some(Ty::Int(IntTy::Usize)))?;
                (elem.ty(), TExprKind::Index { base, index: Box::new(index) })
            }
            ExprKind::For(payload) => {
                let ForExpr { binding, second, iter, body } = &**payload;
{
                return self.check_for(binding, second, iter, body, span)
            }
            }
            ExprKind::IndexAssign { base, index, value } => {
                if matches!(index.kind, ExprKind::Range { .. }) {
                    refusal(self.diags, span, "a slice assignment (`a[1..3] = …`)");
                    return Err(());
                }
                let (base, elem) = self.check_index_base(base, span)?;
                self.check_place_can_write(&base, span, true)?;
                let index = self.check_expr(index, Some(Ty::Int(IntTy::Usize)))?;
                let value = self.check_expr(value, Some(elem.ty()))?;
                (Ty::Unit, TExprKind::IndexAssign { base, index: Box::new(index), value: Box::new(value) })
            }
            ExprKind::StructLit(payload) => {
                let StructLitExpr { path, fields, .. } = &**payload;
{
                let (def, variant) = self.struct_lit_target(path, span)?;
                let Some(adt) = self.res.adt(def).cloned() else { return Err(()) };
                let Some(variant_def) = adt.variants.get(variant as usize).cloned() else { return Err(()) };
                // The instantiation this literal builds: the expected type's
                // arguments when it names this same template, and one open generic
                // per parameter otherwise.
                let param_count = self.res.params(def).len();
                let mut inst = match expected.map(|ty| self.decompose(self.representative(ty))) {
                    Some(Some((want, args))) if want == def && args.len() == param_count => args,
                    _ => (0..param_count).map(|_| self.fresh_generic(span)).collect(),
                };
                if inst.len() != param_count {
                    inst = (0..param_count).map(|_| self.fresh_generic(span)).collect();
                }
                let mut variant_def = variant_def;
                for field in &mut variant_def.fields {
                    field.ty = self.res.subst_shape(&mut *self.store, field.ty, &inst);
                }
                // Every initialiser against the variant's own fields, in
                // declaration order: a missing field is E0063, an unknown one
                // E0560, a repeated one E0062 — rustc's three.
                let mut slots: Vec<Option<TExpr>> = vec![None; variant_def.fields.len()];
                for (field, init, field_span) in fields {
                    let position = variant_def.fields.iter().enumerate().find_map(|(index, candidate)| {
                        let matched = match (&candidate.name, field) {
                            (Some(name), FieldName::Named(written)) => name == written,
                            (None, FieldName::Index(written)) => index as u32 == *written,
                            _ => false,
                        };
                        matched.then_some(index)
                    });
                    let Some(index) = position else {
                        self.diags.error(
                            Code::NO_SUCH_FIELD,
                            *field_span,
                            format!("struct `{}` has no field named `{}`", adt.name, field.describe()),
                        );
                        return Err(());
                    };
                    if slots[index].is_some() {
                        self.diags.error(
                            Code::DUPLICATE_FIELD,
                            *field_span,
                            format!("field `{}` specified more than once", field.describe()),
                        );
                        return Err(());
                    }
                    // A field the reading module may not see cannot be
                    // initialised from it either: rustc's E0451.
                    if !self.field_readable(def, index as u32) {
                        self.diags.error(
                            Code::PRIVATE_FIELD_INIT,
                            *field_span,
                            format!("field `{}` of struct `{}` is private", field.describe(), adt.name),
                        );
                        return Err(());
                    }
                    let ty = variant_def.fields[index].ty;
                    slots[index] = Some(self.check_expr(init, Some(ty))?);
                }
                let mut checked = Vec::with_capacity(slots.len());
                for (index, slot) in slots.into_iter().enumerate() {
                    match slot {
                        Some(value) => checked.push(value),
                        None => {
                            self.diags.error(
                                Code::MISSING_FIELD,
                                span,
                                format!(
                                    "missing field `{}` in initializer of `{}`",
                                    variant_def.fields[index].name.clone().unwrap_or_else(|| index.to_string()),
                                    adt.name
                                ),
                            );
                            return Err(());
                        }
                    }
                }
                let variant_kind = match adt.kind {
                    AdtKind::Struct => None,
                    AdtKind::Enum => Some(variant),
                };
                (self.res.app(def, inst.clone()), TExprKind::Struct { def, inst, variant: variant_kind, fields: checked })
            }
            }
            // `*place`: reading what the place points at. The place walk does the
            // type work, and the read itself is a copy out of that place — or a
            // move, when the place is a box's pointee and the value is not `Copy`.
            ExprKind::Unary(UnOp::Deref, inner) => {
                // `*b"…"` is the array the literal is. A byte string is a reference
                // to its own bytes and `[u8; N]` copies, so the star is the value —
                // which is how a `const` reads a byte table it holds.
                if let ExprKind::ByteStr(bytes) = &inner.kind {
                    let value = self.byte_string_value(bytes, span)?;
                    let ty = self.expect(span, value.ty, expected)?;
                    return Ok(TExpr { ty, ..value });
                }
                // A `*` over a raw pointer, or over a reference to a number, is not
                // a place walk at all: a raw pointer is no place, and its read is
                // the one an `unsafe` block exists to permit. The pointer's own
                // place is read for its type only, so nothing here is moved.
                if self.is_place(inner) {
                    // The pointer's own place is read for its type only, so nothing
                    // here is moved.
                    if let Ok((_, inner_ty)) = self.check_place(inner) {
                        if let Some(pointee) = self.deref_scalar_pointee(inner_ty, span)? {
                            let value = self.check_expr(inner, None)?;
                            let ty = self.expect(span, pointee, expected)?;
                            return Ok(TExpr { ty, span, kind: TExprKind::Deref(Box::new(value)) });
                        }
                    }
                } else {
                    // A temporary names no storage, so there is nothing to move: its
                    // type is its own and a `*` over it is read here.
                    let value = self.check_expr(inner, None)?;
                    if let Some(pointee) = self.deref_scalar_pointee(value.ty, span)? {
                        let ty = self.expect(span, pointee, expected)?;
                        return Ok(TExpr { ty, span, kind: TExprKind::Deref(Box::new(value)) });
                    }
                }
                if self.is_place(expr) {
                    let (place, ty) = self.check_place(expr)?;
                    // A non-`Copy` value read out of a box moves: the allocation's
                    // owner is the new binding now, so the box is released without
                    // the pointee's glue. Anything `Copy` is an ordinary copy and
                    // the box keeps its value.
                    if !self.is_copy_ty(ty) {
                        // Only a box can give its value away. The box is the type
                        // the star is applied *to*, which is the whole place only
                        // when the star is the first projection: `*h.b` stars a
                        // field and `**b` stars another box.
                        let starred = self.place_type_before_last_deref(&place);
                        let starred_is_box = starred.is_some_and(|ty| matches!(self.representative(ty), Ty::Box(_)));
                        // A smart pointer hands out a copy through its own `Deref`,
                        // which is a read and not a move, so it falls through to
                        // the copy below.
                        let reads_smart_pointer = !starred_is_box
                            && self.smart_pointer_argument(starred.unwrap_or(ty)).is_some();
                        if !reads_smart_pointer {
                            if let [TProjection::Deref] = place.projections.as_slice() {
                                if starred_is_box {
                                    self.move_out(place.local, expr.span)?;
                                    return Ok(TExpr { ty, span, kind: TExprKind::BoxTake { place } });
                                }
                                refusal(self.diags, span, "a value read through a reference (`let x = *r;`, `match *r`)");
                                return Err(());
                            }
                            if starred_is_box {
                                // A box reached through a field (`*h.b`) or another
                                // box (`**b`): the box belongs to its own owner, so
                                // taking the pointee out leaves that owner freeing
                                // and dropping again.
                                refusal(
                                    self.diags,
                                    span,
                                    "moving a value out of a box reached through a field or another box (`*h.b`, `**b`)",
                                );
                                return Err(());
                            }
                            refusal(self.diags, span, "a value read through a reference (`let x = *r;`, `match *r`)");
                        }
                    }
                    (ty, TExprKind::Read { place })
                } else {
                    // A base that names no storage: `*m.lock().unwrap()` reads
                    // through a temporary, which is the shape a field of a
                    // temporary takes here. Anything else — `*make()`, `*a[0]` —
                    // is refused by name, because rustc's answer is an E0070 code
                    // this build has no refusal for.
                    let base = self.check_expr(inner, None)?;
                    let base_ty = self.representative(base.ty);
                    let through_word = self.smart_pointer_argument(base_ty).is_some()
                        || matches!(base_ty, Ty::Ptr(_) | Ty::Ref { .. } | Ty::AppRef { .. });
                    if through_word {
                        let (via_field, ty) = self.smart_deref_target(base_ty, span)?;
                        (ty, TExprKind::DerefRead { base: Box::new(base), via_field })
                    } else {
                        refusal(
                            self.diags,
                            span,
                            match reaches_index(inner) {
                                true => "a dereference of a place reached through an index (`*a[0]`)",
                                false => "a dereference of a value that is not a place (`*make()`)",
                            },
                        );
                        return Err(());
                    }
                }
            }
            ExprKind::Unary(op, inner) => {
                let inner = self.check_expr(inner, None)?;
                let inner_ty = self.representative(inner.ty);
                let ty = match (op, inner_ty) {
                    // Negation is signed arithmetic: `-x` on a `u8` is E0600, and
                    // accepting it printed a wrapped value where rustc refuses.
                    (UnOp::Neg, Ty::Int(int)) if !int.signed() => {
                        self.diags.error(
                            Code::BAD_UNARY_OPERAND,
                            span,
                            format!("cannot apply unary operator `-` to type `{}`", int.name()),
                        );
                        return Err(());
                    }
                    (UnOp::Neg, ty) if ty.is_numeric() => ty,
                    (UnOp::Not, Ty::Bool) => Ty::Bool,
                    (UnOp::Not, ty) if ty.is_integral() => ty,
                    (op, ty) => {
                        self.diags.error(
                            Code::BAD_UNARY_OPERAND,
                            span,
                            format!("cannot apply unary operator `{}` to type `{}`", op.symbol(), self.shown(ty)),
                        );
                        return Err(());
                    }
                };
                (ty, TExprKind::Unary(*op, Box::new(inner)))
            }
            ExprKind::Binary(op, left, right) => {
                self.check_binary(*op, left, right, span, expected)?
            }
            ExprKind::Assign(payload) => {
                let AssignExpr { place, value } = &**payload;
{
                // A binding declared with no type gets it from its first
                // assignment: `let x;` and then `x = compute();` is how a build
                // script writes a value it fills in on every branch. The value is
                // checked with no expectation, because there is nothing to expect.
                let untyped = match (&place.fields.is_empty(), place.derefs) {
                    (true, 0) => self.lookup_local(&place.base).filter(|local| self.locals[*local as usize].untyped),
                    _ => None,
                };
                match untyped {
                    Some(local) => {
                        let value = self.check_expr(value, None)?;
                        let ty = match self.representative(value.ty) {
                            // The assignment gives the binding no type either
                            // (`x = loop {};`), and rustc has nothing to infer.
                            Ty::Never => {
                                self.diags.error(
                                    Code::TYPE_ANNOTATIONS_NEEDED,
                                    span,
                                    format!(
                                        "type annotations needed: `{}` is assigned a value that never returns",
                                        place.base
                                    ),
                                );
                                return Err(());
                            }
                            ty => ty,
                        };
                        let decl = &mut self.locals[local as usize];
                        decl.ty = ty;
                        decl.untyped = false;
                        decl.init = true;
                        decl.assigned = true;
                        decl.moved = false;
                        (
                            Ty::Unit,
                            TExprKind::Assign {
                                place: TPlace { local, projections: Vec::new() },
                                value: Box::new(value),
                            },
                        )
                    }
                    None => {
                        let (place, place_ty) = self.check_place_target(place)?;
                        let place_ty = self.representative(place_ty);
                        let value = self.check_expr(value, Some(place_ty))?;
                        if place.projections.is_empty() {
                            // A fresh value: the binding is no longer moved-out, and
                            // it holds one from here on.
                            let decl = &mut self.locals[place.local as usize];
                            decl.moved = false;
                            decl.init = true;
                            decl.assigned = true;
                        }
                        (Ty::Unit, TExprKind::Assign { place, value: Box::new(value) })
                    }
                }
            }
            }
            ExprKind::If(payload) => {
                let IfExpr { cond, then, otherwise } = &**payload;
{
                let cond = self.check_expr(cond, Some(Ty::Bool))?;
                // A value moved in one arm is moved after the `if` unless the other
                // arm moves it too — no: it is moved if *either* arm moves it, so
                // the two arms' flags are both taken and merged.
                let before = self.move_flags();
                let before_inits = self.init_flags();
                let then_block = self.check_block(then, expected, span)?;
                // A `then` arm that cannot complete never reaches the join, so its
                // moves are not the join's business (the block already restored
                // them; this is the belt to that braces).
                let then_completes = !then_block.diverges;
                let after_then = self.move_flags();
                let after_then_inits = self.init_flags();
                self.restore_move_flags(&before);
                self.restore_init_flags(&before_inits);
                let else_expr = match otherwise {
                    None => {
                        // rustc's E0317: an `if` with no `else` is only allowed
                        // where the `then` arm has the type `()`.
                        let then_ty = self.representative(then_block.ty);
                        if then_ty != Ty::Unit && then_ty != Ty::Never {
                            self.diags.error(
                                Code::IF_MISSING_ELSE,
                                span,
                                format!(
                                    "`if` may be missing an `else` clause: the `if` has type `{}`",
                                    self.shown(then_ty)
                                ),
                            );
                            return Err(());
                        }
                        None
                    }
                    Some(branch) => Some(self.check_expr(branch, expected.or(Some(then_block.ty)))?),
                };
                // The `else` arm's flags are now current (an arm that diverges
                // restored them at its own block's end); merge the `then` arm's if
                // both paths can reach the join.
                let else_completes = match &else_expr {
                    Some(branch) => !self.expr_diverges(branch),
                    None => true,
                };
                if then_completes && else_completes {
                    self.merge_move_flags(&after_then);
                    self.merge_init_flags(&after_then_inits);
                } else if then_completes {
                    // The `else` never reaches the join, so what the `then` arm
                    // left is the only state the code after the `if` can be in.
                    self.restore_init_flags(&after_then_inits);
                }
                let ty = match &else_expr {
                    None => Ty::Unit,
                    Some(branch) => match self.unify(then_block.ty, branch.ty) {
                        Some(ty) => ty,
                        None => {
                            self.diags.error(
                                Code::TYPE_MISMATCH,
                                span,
                                format!(
                                    "`if` and `else` have incompatible types: expected `{}`, found `{}`",
                                    self.shown(then_block.ty),
                                    self.shown(branch.ty)
                                ),
                            );
                            return Err(());
                        }
                    },
                };
                (ty, TExprKind::If { cond: Box::new(cond), then: then_block, otherwise: else_expr.map(Box::new) })
            }
            }
            ExprKind::While(payload) => {
                let WhileExpr { cond, body } = &**payload;
{
                let cond = self.check_expr(cond, Some(Ty::Bool))?;
                let before = self.move_flags();
                let before_inits = self.init_flags();
                self.loops.push(LoopInfo { broken: false, break_flags: None, break_inits: None });
                let body = match self.check_block(body, Some(Ty::Unit), span) {
                    Ok(body) => body,
                    Err(()) => {
                        self.loops.pop();
                        return Err(());
                    }
                };
                let info = self.loops.pop();
                let exits = info.as_ref().and_then(|info| info.break_flags.clone());
                let exit_inits = info.and_then(|info| info.break_inits);
                self.moved_across_back_edge(&before, span)?;
                self.restore_move_flags(&before);
                self.restore_init_flags(&before_inits);
                if let Some(flags) = exits {
                    self.merge_move_flags(&flags);
                }
                // A `while` can leave without its body running once, so a binding
                // a `break` initialized is initialized after it only when the loop
                // was entered — the `before` state this already restored.
                if let Some(flags) = exit_inits {
                    self.merge_init_flags(&flags);
                }
                (Ty::Unit, TExprKind::While { cond: Box::new(cond), body })
            }
            }
            ExprKind::Loop(payload) => {
                let LoopExpr { body } = &**payload;
{
                let before = self.move_flags();
                let before_inits = self.init_flags();
                self.loops.push(LoopInfo { broken: false, break_flags: None, break_inits: None });
                let body = match self.check_block(body, Some(Ty::Unit), span) {
                    Ok(body) => body,
                    Err(()) => {
                        self.loops.pop();
                        return Err(());
                    }
                };
                let info = self.loops.pop();
                let broken = info.as_ref().is_some_and(|info| info.broken);
                let exits = info.as_ref().and_then(|info| info.break_flags.clone());
                let exit_inits = info.and_then(|info| info.break_inits);
                self.moved_across_back_edge(&before, span)?;
                self.restore_move_flags(&before);
                self.restore_init_flags(&before_inits);
                if let Some(flags) = exits {
                    self.merge_move_flags(&flags);
                }
                // A `loop` leaves only through a `break`, so the state every
                // `break` left is the state after it — including for a binding the
                // loop's own body initialized, which a `while` cannot claim.
                if let Some(flags) = exit_inits {
                    self.restore_init_flags(&flags);
                }
                // `loop` with a `break` has the type `()`; without one it diverges.
                let ty = match broken {
                    true => Ty::Unit,
                    false => Ty::Never,
                };
                (ty, TExprKind::Loop { body })
            }
            }
            ExprKind::Block(body) => {
                let block = self.check_block(body, expected, span)?;
                (block.ty, TExprKind::Block(block))
            }
            ExprKind::Try(inner) => return self.check_try(inner, span),
            ExprKind::Return(value) => {
                let mut ret = self.representative(self.ret);
                // A closure that declared no return type holds an open slot, and a
                // bare `return;` is what settles it on `()`: rustc runs `|| { return;
                // }`, and asking the slot to equal `()` before anything has written it
                // is E0069 for a program that is fine.
                if value.is_none() {
                    if let Ty::GenVar(index) = ret {
                        if let Some(cell) = self.generic.get_mut(index as usize) {
                            if cell.0.is_none() {
                                cell.0 = Some(Ty::Unit);
                            }
                        }
                        ret = Ty::Unit;
                    }
                }
                let value = match value {
                    None if ret == Ty::Unit => None,
                    None => {
                        self.diags.error(
                            Code::RETURN_STATEMENT_WITHOUT_VALUE,
                            span,
                            format!("`return;` in a function whose return type is `{}`", self.shown(ret)),
                        );
                        return Err(());
                    }
                    Some(_) if ret == Ty::Unit => {
                        self.diags.error(
                            Code::TYPE_MISMATCH,
                            span,
                            format!("`return` with a value in the function `{}`, whose return type is `()`", self.owner_name),
                        );
                        return Err(());
                    }
                    Some(value) => Some(Box::new(self.check_expr(value, Some(ret))?)),
                };
                (Ty::Never, TExprKind::Return(value))
            }
            ExprKind::Break => {
                let flags = self.move_flags();
                let inits = self.init_flags();
                match self.loops.last_mut() {
                    Some(info) => {
                        info.broken = true;
                        match &mut info.break_flags {
                            Some(seen) => {
                                for (seen, now) in seen.iter_mut().zip(&flags) {
                                    *seen = *seen || *now;
                                }
                            }
                            None => info.break_flags = Some(flags),
                        }
                        match &mut info.break_inits {
                            Some(seen) => {
                                for (seen, now) in seen.iter_mut().zip(&inits) {
                                    *seen = *seen && *now;
                                }
                            }
                            None => info.break_inits = Some(inits),
                        }
                    }
                    None => {
                        self.diags.error(Code::BREAK_OUTSIDE_LOOP, span, "`break` outside of a loop");
                        return Err(());
                    }
                }
                (Ty::Never, TExprKind::Break)
            }
            ExprKind::Continue => {
                if self.loops.is_empty() {
                    self.diags.error(Code::BREAK_OUTSIDE_LOOP, span, "`continue` outside of a loop");
                    return Err(());
                }
                (Ty::Never, TExprKind::Continue)
            }
            ExprKind::Fmt(payload) => {
                let FmtExpr { target, pieces } = &**payload;
{
                let fallback = &self.res.builtins;
                let Some(formatter) = fallback.formatter else {
                    refusal(self.diags, span, "a formatting macro, and this crate was built without its `core::fmt` floor");
                    return Err(());
                };
                let builtins = fallback.clone();
                let mut parts = Vec::with_capacity(pieces.len());
                for piece in pieces {
                    match piece {
                        FmtPiece::Lit(text) => parts.push(TFmtPart::Lit(text.clone())),
                        FmtPiece::Arg { expr, debug } => {
                            let arg = self.check_format_arg(expr)?;
                            let ty = self.representative(arg.ty);
                            let made = self.fmt_parts(arg, ty, *debug, span)?;
                            parts.extend(made);
                        }
                    }
                }
                let (out, target) = match target {
                    FmtTarget::Stdout => (
                        Ty::Unit,
                        TFmtTarget::Sink { kind: 1, formatter: Ty::Adt(formatter), panic: false },
                    ),
                    FmtTarget::Stderr => (
                        Ty::Unit,
                        TFmtTarget::Sink { kind: 2, formatter: Ty::Adt(formatter), panic: false },
                    ),
                    FmtTarget::Panic => (
                        Ty::Never,
                        TFmtTarget::Sink { kind: 2, formatter: Ty::Adt(formatter), panic: true },
                    ),
                    // `format!` answers this build's `String`: the formatter's
                    // sink is its own heap buffer, and taking it apart is what the
                    // backend does when the macro's value is produced.
                    FmtTarget::Buffer => (
                        Ty::String,
                        TFmtTarget::Sink { kind: 0, formatter: Ty::Adt(formatter), panic: false },
                    ),
                    FmtTarget::Writer(writer) => {
                        let writer = self.check_expr(writer, None)?;
                        let usable = matches!(
                            self.representative(writer.ty),
                            Ty::Ref { def, mutable: true } if def == formatter
                        );
                        if !usable {
                            self.diags.error(
                                Code::TYPE_MISMATCH,
                                writer.span,
                                format!(
                                    "mismatched types: `write!` writes through a `&mut Formatter`, and this is `{}`",
                                    self.shown(writer.ty)
                                ),
                            );
                            return Err(());
                        }
                        // `write!` is a `write_fmt` call in rustc, so its value is
                        // the nominal `core::fmt::Result` — the type a `fmt` body
                        // returns and the one `write!(f, …)?` propagates. The writes
                        // this build lowers cannot fail, so the value is always
                        // `Ok(())`; what matters is that its type is the same one a
                        // `Result`-returning body has.
                        let Some(result) = builtins.result else {
                            refusal(self.diags, span, "a formatting macro, and this crate was built without its `core::fmt` floor");
                            return Err(());
                        };
                        (Ty::Adt(result), TFmtTarget::Writer(Box::new(writer)))
                    }
                };
                (out, TExprKind::Fmt { target, parts })
            }
            }
            // A panic never returns, and it is typed the way rustc types it:
            // `panic!("x")` is `!`, so `fn f() -> u8 { panic!("x") }` is a body
            // whose tail never comes back. The formatted spelling lowers through
            // the formatter and is `!` for the same reason; `()` here made the two
            // spellings disagree about the same macro.
            ExprKind::Panic { message } => (Ty::Never, TExprKind::Panic { message: message.clone() }),
            ExprKind::Macro(payload) => {
                let MacroExpr { path, .. } = &**payload;
{
                // Expansion owns macros: one that reached the checker is this
                // compiler's own bug, not a construct.
                self.diags.not_built(span, &format!("the macro `{}!`", path.join("::")));
                return Err(());
            }
            }
            ExprKind::Unsupported(what) => {
                refusal(self.diags, span, what);
                return Err(());
            }
            ExprKind::NotAValue => {
                self.diags.error(Code::NOT_ASSIGNABLE, span, "invalid left-hand side of assignment".to_owned());
                return Err(());
            }
        };
        // A function item, and a closure that captured nothing, become a function
        // pointer where one is expected: the first is already an address and the
        // second is the first of its two words.
        if let Some(want) = expected.map(|ty| self.representative(ty)) {
            if matches!(want, Ty::FnPtr(_)) && (matches!(kind, TExprKind::FnItem(_)) || self.captures_nothing(ty)) {
                let inner = TExpr { ty, span, kind };
                return Ok(TExpr { ty: want, span, kind: TExprKind::CoerceFnPtr(Box::new(inner)) });
            }
            // `&[T; N]` / `&mut [T; N]` where `&[T]` / `&mut [T]` is wanted: a
            // written array reference is one word (`RefTo`), a slice is two, so
            // the place the value names becomes the `MakeSlice` a bare `&arr`
            // builds — here, where the kind is still in hand, rather than in
            // `expect`, which sees only types.
            if let Ty::Slice { elem: want_elem, mutable: want_mut } = want {
                if let Ty::RefTo { pointee, mutable: got_mut } = self.representative(ty) {
                    if (!want_mut || got_mut) && !matches!(kind, TExprKind::Borrow { .. }) {
                        if let Some(Ty::Array { elem: got_elem, len }) =
                            self.store.pointee_of(pointee).map(|ty| self.representative(ty))
                        {
                            if got_elem == want_elem {
                                // The place holds the array's address (one word),
                                // so the slice is made one dereference in.
                                let place = match &kind {
                                    TExprKind::Local(local) => Some(TPlace {
                                        local: *local,
                                        projections: vec![TProjection::Deref],
                                    }),
                                    TExprKind::Read { place } => {
                                        let mut place = place.clone();
                                        place.projections.push(TProjection::Deref);
                                        Some(place)
                                    }
                                    _ => None,
                                };
                                if let Some(place) = place {
                                    return Ok(TExpr {
                                        ty: want,
                                        span,
                                        kind: TExprKind::MakeSlice { place, mutable: want_mut, elem: want_elem, len },
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        let ty = self.expect(span, ty, expected)?;
        Ok(TExpr { ty, span, kind })
    }
}

/// Resolve every inference variable, range-check every literal, and build each
/// `println!`'s `printf` format. Returns `false` with a diagnostic when a literal
/// does not fit the type it landed in.
fn finalize_body(
    body: &mut CheckedBody,
    vars: &[VarCell],
    generic: &[(Option<Ty>, Span)],
    store: &mut Store,
    res: &mut Resolution,
    diags: &mut Diags,
    lints: busty_diag::Lints,
) -> bool {
    // What each binding is known to hold, for the two errors rustc reports at
    // compile time: `let a: i8 = 100; let b: i8 = 100; a + b` is rustc's
    // `arithmetic_overflow`, and `let d = 0; 10 / d` is its `unconditional_panic`.
    // Only an immutable binding is tracked, because only it cannot be reassigned.
    let values = vec![None; body.locals.len()];
    let bools = vec![None; body.locals.len()];
    let mutable: Vec<bool> = body.locals.iter().map(|local| local.mutable).collect();
    let mut ctx = Finalize {
        vars,
        generic,
        store,
        res,
        diags,
        ok: true,
        values,
        bools,
        mutable,
        reachable: true,
        lints,
        reported: Vec::new(),
        pending_instances: Vec::new(),
        reported_size: false,
        span: Span::DUMMY,
    };
    for local in &mut body.locals {
        local.ty = ctx.resolve(local.ty);
        if ctx.pending_instances.first().is_some() {
            // The binding is where the type is written or settled, so it is the line
            // the refusal names, and the count is the count of the type at that line
            // — the whole value, however many instances it nests.
            let ty = local.ty;
            let elements = laid_out_shape(ctx.res, &mut *ctx.store, ty);
            ctx.pending_instances.clear();
            ctx.report_instance(local.span, elements);
        }
    }
    for param in &mut body.sig.params {
        *param = ctx.resolve(*param);
    }
    body.sig.ret = ctx.resolve(body.sig.ret);
    ctx.block(&mut body.block);
    body.ty = ctx.resolve(body.ty);
    ctx.ok
}

struct Finalize<'a> {
    vars: &'a [VarCell],
    /// The generic arguments each call site left open, and where it left them.
    generic: &'a [(Option<Ty>, Span)],
    store: &'a mut Store,
    res: &'a mut Resolution,
    /// The generic variables already reported, so one unresolved call is one
    /// E0282 rather than one per place its type was read.
    reported: Vec<u32>,
    /// Instances found oversized while a type was settled, which have no span of
    /// their own: the binding pass reports them at the binding's line, and the walk
    /// reports a value no binding carries at the expression that built it.
    pending_instances: Vec<DefId>,
    /// Whether this body has already been refused for an instance's size.
    reported_size: bool,
    /// The expression being walked, which is the span a materialisation that
    /// cannot be built is reported at.
    span: Span,
    diags: &'a mut Diags,
    ok: bool,
    /// The value of each binding the folder knows, by `LocalId`.
    values: Vec<Option<i128>>,
    /// The truth of each binding the folder knows, by `LocalId`: a guard held in
    /// a binding prunes its branch the same way a written `true` does.
    bools: Vec<Option<bool>>,
    /// Which bindings may be reassigned: a `mut` binding's value is not a
    /// constant, however it was initialised.
    mutable: Vec<bool>,
    /// How loudly each lint this folder stands in for is reported.
    lints: busty_diag::Lints,
    /// How many `break` statements have been walked inside the loop body being
    /// analysed: a `while` with a constant-true guard and no `break` never
    /// completes, and neither does a `loop` with no `break`.
    /// Whether the code being walked can run. rustc's `arithmetic_overflow` and
    /// `unconditional_panic` are lints on reachable MIR, so a division behind a
    /// guard that folds away is not an error; a block whose guard folds to a
    /// constant that excludes it, and everything after a diverging statement, is
    /// walked with this false.
    reachable: bool,
}

impl Finalize<'_> {
    /// The vtable for `dyn trait_def` over `concrete`, interned, or the row of a
    /// table that cannot be built.
    ///
    /// One entry per flattened method, in the resolver's slot order, each the
    /// impl's method *instantiated*: a `dyn Show` over `Pair<i64>` holds
    /// `Pair<i64>`'s clone of `show`, which is the same clone a direct call
    /// reaches. A missing impl is refused here rather than emitted as an entry
    /// that names nothing — the checker asked the same question at the coercion
    /// and this is the second half of it, where the type is known.
    fn build_vtable(&mut self, trait_def: DefId, concrete: Ty, span: Span) -> u32 {
        let concrete = self.resolve(concrete);
        let Ty::Adt(def) = concrete else {
            refusal(
                self.diags,
                span,
                &format!("a trait object over `{}` (only a struct or an enum this crate declares has a vtable here)", self.res.ty_name(concrete)),
            );
            self.ok = false;
            return NO_VTABLE;
        };
        let mut methods = Vec::new();
        for (declaring, index) in self.res.vtable_methods(trait_def) {
            let Some(method) = self.res.trait_method(declaring, index).cloned() else { continue };
            let Some((method_def, inst)) = self.res.impl_method(concrete, declaring, &method.name) else {
                let trait_name = self.res.trait_name(self.store, declaring);
                let ty_name = self.res.ty_name(concrete);
                self.diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    span,
                    format!("the trait bound `{ty_name}: {trait_name}` is not satisfied: `{ty_name}` needs an `impl {trait_name}` before it can be a `dyn {}`", self.res.trait_name(self.store, trait_def)),
                );
                self.ok = false;
                return NO_VTABLE;
            };
            // An impl for a concrete type has nothing to instantiate; a generic
            // one resolves here, and its body joins the work list like any other
            // call's.
            let args: Vec<Ty> = inst.iter().map(|arg| self.resolve(*arg)).collect();
            let method_def = match self.res.instantiate(self.store, method_def, &args) {
                Some(clone) => clone,
                None => {
                    busty_resolve::report_instantiation_failure(self.store, self.res, method_def, span, self.diags);
                    self.ok = false;
                    return NO_VTABLE;
                }
            };
            methods.push(method_def);
        }
        self.store.intern_vtable(busty_store::VTableRow { trait_def, concrete: def, methods })
    }

    /// One `BUSTY002` for an instance too large to lay out, at the line that wrote
    /// it. One per body: a value that nests two instances is one fact about what
    /// the backend lays out, and a reader is owed one place to start.
    fn report_instance(&mut self, span: Span, elements: u64) {
        refusal(
            self.diags,
            span,
            &format!(
                "a constructed instance holding {elements} elements in total (more than the {} this backend lays out)",
                busty_store::MAX_ARRAY_LEN
            ),
        );
        self.ok = false;
        self.reported_size = true;
    }

    fn representative(&self, ty: Ty) -> Ty {
        match ty {
            Ty::IntVar(i) | Ty::FloatVar(i) => match self.vars.get(i as usize).and_then(|cell| cell.bound) {
                Some(bound) => self.representative(bound),
                None => ty,
            },
            Ty::GenVar(i) => match self.generic.get(i as usize).and_then(|(bound, _)| *bound) {
                Some(bound) => self.representative(bound),
                None => ty,
            },
            other => other,
        }
    }

    /// The concrete type a variable stands for: rustc's fallback is `i32` for an
    /// unconstrained integer and `f64` for an unconstrained float, and a generic
    /// argument still open at the end of its body has no fallback at all — that is
    /// E0282, and guessing would compile a program rustc refuses.
    ///
    /// An applied type whose arguments are now settled becomes the instantiation
    /// it names: this is the step where `Pair<?0>` turns into the clone codegen has
    /// a layout for.
    fn resolve(&mut self, ty: Ty) -> Ty {
        match self.representative(ty) {
            // An array or a slice whose element the checker left open settles on
            // rustc's fallback once the body is done: `i32` for an integer, `f64`
            // for a float.
            // A tuple settles element by element and re-interns: `let t = (1, 2)`
            // holds `(i32, i32)` once the two literals have their fallback, and a
            // tuple of an instantiated `App` holds the clone.
            Ty::Tuple(index) => match self.store.tuple_of(index).map(|elements| elements.to_vec()) {
                Some(elements) => {
                    let settled: Vec<Ty> = elements.into_iter().map(|element| self.resolve(element)).collect();
                    Ty::Tuple(self.store.intern_tuple(&settled))
                }
                None => ty,
            },
            Ty::Array { elem, len } => Ty::Array { elem: self.resolve_elem(elem), len },
            Ty::Slice { elem, mutable } => Ty::Slice { elem: self.resolve_elem(elem), mutable },
            Ty::PrimRef { elem, mutable } => Ty::PrimRef { elem: self.resolve_elem(elem), mutable },
            Ty::RawPtr { elem, mutable } => Ty::RawPtr { elem: self.resolve_elem(elem), mutable },
            Ty::OptRef { elem, mutable } => Ty::OptRef { elem: self.resolve_elem(elem), mutable },
            Ty::Option { elem } => Ty::Option { elem: self.resolve_elem(elem) },
            Ty::IntVar(_) => Ty::Int(IntTy::I32),
            Ty::FloatVar(_) => Ty::Float(busty_store::FloatTy::F64),
            Ty::GenVar(index) => {
                if !self.reported.contains(&index) {
                    self.reported.push(index);
                    let span = self.generic.get(index as usize).map(|(_, span)| *span).unwrap_or(Span::DUMMY);
                    self.diags.error(
                        Code::TYPE_ANNOTATION_NEEDED,
                        span,
                        "type annotations needed: a generic argument is not determined by this call's arguments or its expected type",
                    );
                    self.ok = false;
                }
                Ty::Int(IntTy::I32)
            }
            // An address settles its pointee: a body may hold `__ptr<?0>` from one
            // path and `__ptr<Config>` from another, and the two are one type once
            // `?0` is known. Interning is what makes them one.
            Ty::Ptr(pointee) => match self.store.pointees.get(pointee as usize).copied() {
                Some(target) => {
                    let settled = self.resolve(target);
                    Ty::Ptr(self.store.intern_pointee(settled))
                }
                None => ty,
            },
            Ty::App(id) => {
                let Some((def, args)) = self.res.apps.get(id as usize).map(|(d, a)| (*d, a.to_vec())) else { return ty };
                let args: Vec<Ty> = args.into_iter().map(|arg| self.resolve(arg)).collect();
                let params = self.res.params(def).to_vec();
                for (arg, bound, bound_args) in self.res.broken_bounds(def, &args) {
                    let trait_name = self.res.bound_name(bound, &bound_args, &params);
                    let arg_name = self.res.ty_name(arg);
                    self.diags.error(
                        Code::TRAIT_NOT_IMPLEMENTED,
                        self.span,
                        format!("the trait bound `{arg_name}: {trait_name}` is not satisfied"),
                    );
                    self.ok = false;
                    return ty;
                }
                // The associated-type bindings the instantiation breaks, answered
                // the same way the trait bounds above are: nothing here binds the
                // name, or it binds a different type than the bound asks for.
                if let Some((arg, trait_def, name, want, found)) =
                    self.res.broken_assoc_bounds(self.store, &params, &args).into_iter().next()
                {
                    self.res.reported_assoc = Some((arg, trait_def, name.clone()));
                    let trait_name = self.res.trait_name(self.store, trait_def);
                    let arg_name = self.res.ty_name(arg);
                    let want_name = self.res.ty_name(want);
                    let message = match found {
                        Some(found) => {
                            let found_name = self.res.ty_name(found);
                            format!("the trait bound `{arg_name}: {trait_name}` is not satisfied: the associated type `{name}` is `{found_name}`, not `{want_name}`")
                        }
                        None => format!("the trait bound `{arg_name}: {trait_name}` is not satisfied: nothing here binds the associated type `{name}`, and the bound asks for `{want_name}`"),
                    };
                    self.diags.error(Code::ASSOC_TYPE_MISMATCH, self.span, message);
                    self.ok = false;
                    return ty;
                }
                match self.res.instantiate(self.store, def, &args) {
                    Some(clone) => {
                        // Inference is what settles this instance, so this is where a
                        // constructed one is measured: `Pair { a: [0; 40000], b: [1;
                        // 40000] }` writes no type, and `E::V([..], [..])` writes only
                        // its payloads.
                        if !self.reported_size && laid_out_shape(self.res, &mut *self.store, Ty::Adt(clone)) > busty_store::MAX_ARRAY_LEN
                            && !self.pending_instances.contains(&clone)
                        {
                            // The refusal needs the line that wrote the type, and a
                            // type can be resolved before the walk owns a span, so
                            // the instance is queued and reported by whoever knows
                            // where it is.
                            self.pending_instances.push(clone);
                        }
                        Ty::Adt(clone)
                    }
                    None => {
                        busty_resolve::report_instantiation_failure(self.store, self.res, def, self.span, self.diags);
                        self.ok = false;
                        ty
                    }
                }
            }
            Ty::GenRef { var, mutable } => match self.resolve(Ty::GenVar(var)) {
                Ty::Adt(def) => Ty::Ref { def, mutable },
                // The parameter settled on an instantiation that is still an
                // application: build it, and the reference is to the clone.
                Ty::App(id) => {
                    let Some((def, args)) = self.res.apps.get(id as usize).map(|(d, a)| (*d, a.to_vec())) else { return ty };
                    let args: Vec<Ty> = args.into_iter().map(|arg| self.resolve(arg)).collect();
                    match self.res.instantiate(self.store, def, &args) {
                        Some(clone) => Ty::Ref { def: clone, mutable },
                        None => ty,
                    }
                }
                other => {
                    if self.ok {
                        let name = self.res.ty_name(other);
                        self.diags.error(
                            Code::TRAIT_NOT_IMPLEMENTED,
                            Span::DUMMY,
                            format!("a reference to `{name}` is not a type this build has"),
                        );
                        self.ok = false;
                    }
                    ty
                }
            },
            Ty::AppRef { app, mutable } => {
                let Some((def, args)) = self.res.apps.get(app as usize).map(|(d, a)| (*d, a.to_vec())) else { return ty };
                let args: Vec<Ty> = args.into_iter().map(|arg| self.resolve(arg)).collect();
                match self.res.instantiate(self.store, def, &args) {
                    Some(clone) => Ty::Ref { def: clone, mutable },
                    None => ty,
                }
            }
            // A box whose pointee was still an application settles to the box of
            // the clone it names.
            Ty::Box(id) => {
                let Some(pointee) = self.store.pointee_of(id) else { return ty };
                let settled = self.resolve(pointee);
                match settled {
                    Ty::Adt(_) | Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::FnPtr(_) | Ty::Box(_) => {
                        self.store.intern_box(settled)
                    }
                    _ => ty,
                }
            }
            // `T::Item` settles once `T` has: an associated type reaches the type
            // its `impl` binds, and a body finalised with one still open would hand
            // MIR a type with no layout.
            Ty::Assoc(id) => self.settle_assoc(id, None, ty),
            Ty::AssocRef { assoc, mutable } => self.settle_assoc(assoc, Some(mutable), ty),
            other => other,
        }
    }

    /// One associated type after inference. `fallback` is returned when the
    /// projection cannot be settled at all; that case has already been refused.
    fn settle_assoc(&mut self, id: u32, reference: Option<bool>, fallback: Ty) -> Ty {
        let Some(row) = self.res.projection_row(id) else { return fallback };
        let self_ty = self.resolve(row.self_ty);
        let name = self.store.get_str(row.name).unwrap_or_default().to_owned();
        let binding = if self.res.is_closed(self_ty) {
            self.res.assoc_unique(self.store, self_ty, row.trait_def, &name)
        } else {
            None
        };
        let Some(binding) = binding else {
            if self.ok {
                let what = match reference {
                    Some(_) => format!("a reference to the associated type `{name}` (a reference here is to a struct, an enum or a number)"),
                    None => format!("the associated type `{name}`, which this instantiation does not settle"),
                };
                refusal(self.diags, self.span, &what);
                self.ok = false;
            }
            return fallback;
        };
        let binding = self.resolve(binding);
        match (reference, binding) {
            (None, binding) => binding,
            (Some(mutable), Ty::Adt(def)) => Ty::Ref { def, mutable },
            (Some(mutable), Ty::App(app)) => Ty::AppRef { app, mutable },
            (Some(mutable), other) => match ElemTy::of(other) {
                Some(elem) if !elem.is_open() => Ty::PrimRef { elem, mutable },
                _ => other,
            },
        }
    }

    /// One element after inference: a bound variable's type, or rustc's fallback
    /// for a variable nothing settled.
    fn resolve_elem(&mut self, elem: ElemTy) -> ElemTy {
        let fallback = match elem {
            ElemTy::FloatVar(_) => ElemTy::Float(FloatTy::F64),
            ElemTy::IntVar(_) => ElemTy::Int(IntTy::I32),
            other => return other,
        };
        match ElemTy::of(self.representative(elem.ty())) {
            Some(settled) if !settled.is_open() => settled,
            _ => fallback,
        }
    }

    /// Settle one call site's generic arguments and rewrite its callee to the
    /// instantiation they name, checking every bound on the way. A call whose
    /// argument does not satisfy a bound is rustc's E0277 at that call.
    fn instantiate_callee(&mut self, callee: &mut DefId, inst: &mut Vec<Ty>, span: Span) {
        if inst.is_empty() {
            return;
        }
        let args: Vec<Ty> = inst.iter().map(|arg| self.resolve(*arg)).collect();
        let params = self.res.params(*callee).to_vec();
        if let Some((kind, message)) = call_bound_failure(self.store, self.res, &params, &args) {
            let code = match kind {
                Some(_) => Code::CLOSURE_KIND_MISMATCH,
                None => Code::TRAIT_NOT_IMPLEMENTED,
            };
            self.diags.error(code, span, message);
            self.ok = false;
        }
        for (param, arg) in params.iter().zip(args.iter()) {
            for (bound, bound_args) in self.res.param_bounds(param) {
                if !self.res.bound_holds_in(*arg, bound, bound_args, &args) {
                    let trait_name = self.res.bound_name(bound, bound_args, &params);
                    let arg_name = self.res.ty_name(*arg);
                    self.diags.error(
                        Code::TRAIT_NOT_IMPLEMENTED,
                        span,
                        format!("the trait bound `{arg_name}: {trait_name}` is not satisfied"),
                    );
                    self.ok = false;
                }
            }
        }
        match self.res.instantiate(self.store, *callee, &args) {
            Some(def) => {
                *callee = def;
                inst.clear();
            }
            None => {
                busty_resolve::report_instantiation_failure(self.store, self.res, *callee, span, self.diags);
                self.ok = false;
            }
        }
    }

    /// A concrete instantiation of an applied type, so an expression's own type
    /// names a real `Adt` with a layout rather than the open `App` the checker
    /// holds while a body is open. A `fmt` call's `Result<(), Error>` becomes the
    /// clone the code generator lays out.
    fn concrete(&mut self, ty: Ty, span: Span) -> Ty {
        let Ty::App(id) = ty else { return ty };
        let Some((def, args)) = self.res.apps.get(id as usize).map(|(d, a)| (*d, a.to_vec())) else { return ty };
        let args: Vec<Ty> = args.iter().map(|arg| self.resolve(*arg)).collect();
        match self.res.instantiate(self.store, def, &args) {
            Some(clone) => Ty::Adt(clone),
            None => {
                busty_resolve::report_instantiation_failure(self.store, self.res, def, span, self.diags);
                self.ok = false;
                ty
            }
        }
    }

    /// Report one folded constant problem at the level the lint is set to. A
    /// `Warn` level means the program still builds (as it does under rustc), and
    /// the operation then wraps or traps at run time, which is what this build
    /// does with a value it cannot fold.
    fn lint(&mut self, level: busty_diag::LintLevel, code: Code, span: Span, message: String) {
        match level {
            busty_diag::LintLevel::Deny | busty_diag::LintLevel::Forbid => {
                self.diags.error(code, span, message);
                self.ok = false;
            }
            busty_diag::LintLevel::Warn => {
                self.diags.push(busty_diag::Diagnostic::warning(Some(code), span, message))
            }
            busty_diag::LintLevel::Allow => {}
        }
    }

    /// Whether a block cannot complete: one of its statements cannot complete, or
    /// its tail cannot. The *block's own* type does not say this — an arm's `!` is
    /// unified with the type it fills, which is why `{ return; }` reads as `()` —
    /// so the shape is read structurally, statement by statement, and a statement
    /// is only asked about while the ones before it can still complete.
    fn block_diverges(&self, block: &TBlock) -> bool {
        for stmt in &block.stmts {
            let diverges = match stmt {
                TStmt::Expr(expr) => self.diverges(expr),
                TStmt::Let { init, .. } => init.as_ref().is_some_and(|init| self.diverges(init)),
                TStmt::LetPat { init, .. } => self.diverges(init),
            };
            if diverges {
                return true;
            }
        }
        block.tail.as_ref().is_some_and(|tail| self.diverges(tail))
    }

    /// Whether an expression can still complete, read from the shape rather than
    /// from the type: `if` unifies its arms, so `if a { return; } else { return; }`
    /// is `!` while its statement reads `()`. What this decides is whether the
    /// constant folder reaches a statement at all, so the reading follows the
    /// *reachability* rustc's own folding lints follow: a guard that folds leaves
    /// only the branch it takes, `while true` with no reachable `break` never
    /// finishes, and a `loop` finishes only through a `break` of its own that can
    /// run. rustc's own `unreachable_code` lint reads the syntax instead and prints
    /// nothing for `while true { }`; this build has no such diagnostic, so what it
    /// matches is the folding, and `corpus/src/bin/p19_unreachable.rs` against a
    /// real rustc build is where the rule is pinned.
    fn diverges(&self, expr: &TExpr) -> bool {
        match &expr.kind {
            TExprKind::Return(_) | TExprKind::Break | TExprKind::Continue => true,
            TExprKind::Block(block) => self.block_diverges(block),
            TExprKind::If { cond, then, otherwise } => {
                let then_diverges = self.block_diverges(then);
                let else_diverges =
                    otherwise.as_ref().is_some_and(|branch| self.diverges(branch));
                match (self.const_bool(cond), otherwise.is_some()) {
                    (Some(true), _) => then_diverges,
                    (Some(false), true) => else_diverges,
                    (Some(false), false) => false,
                    (None, true) => then_diverges && else_diverges,
                    (None, false) => false,
                }
            }
            TExprKind::While { cond, body } => {
                self.const_bool(cond) == Some(true) && !self.block_breaks(body)
            }
            TExprKind::Loop { body } => !self.block_breaks(body),
            _ => matches!(self.representative(expr.ty), Ty::Never),
        }
    }

    /// Whether a block holds a `break` for the loop around it that can actually
    /// run. A `break` inside a nested loop belongs to that loop, one behind a guard
    /// that folds away never runs, and one after a statement that cannot complete
    /// is unreachable — counting any of them would keep code alive that rustc's
    /// folding never reaches.
    fn block_breaks(&self, block: &TBlock) -> bool {
        for stmt in &block.stmts {
            let (breaks, diverges) = match stmt {
                TStmt::Expr(expr) => (self.expr_breaks(expr), self.diverges(expr)),
                TStmt::Let { init, .. } => match init {
                    Some(init) => (self.expr_breaks(init), self.diverges(init)),
                    None => (false, false),
                },
                TStmt::LetPat { init, otherwise, .. } => (
                    self.expr_breaks(init)
                        || otherwise.as_ref().is_some_and(|block| self.expr_breaks(block)),
                    self.diverges(init)
                        || otherwise.as_ref().is_some_and(|block| self.diverges(block)),
                ),
            };
            if breaks {
                return true;
            }
            if diverges {
                return false;
            }
        }
        block.tail.as_ref().is_some_and(|tail| self.expr_breaks(tail))
    }

    /// Whether an expression holds a `break` for the loop around it. A `break`
    /// inside a nested `while` or `loop` targets that loop, not this one.
    fn expr_breaks(&self, expr: &TExpr) -> bool {
        match &expr.kind {
            TExprKind::Break => true,
            TExprKind::While { .. } | TExprKind::Loop { .. } => false,
            TExprKind::Block(block) => self.block_breaks(block),
            TExprKind::If { cond, then, otherwise } => {
                let then_breaks = self.block_breaks(then);
                let else_breaks = otherwise
                    .as_ref()
                    .is_some_and(|branch| self.expr_breaks(branch));
                match (self.const_bool(cond), otherwise.is_some()) {
                    (Some(true), _) => then_breaks,
                    (Some(false), true) => else_breaks,
                    (Some(false), false) => false,
                    (None, true) => then_breaks || else_breaks,
                    (None, false) => then_breaks,
                }
            }
            _ => false,
        }
    }

    /// The truth of a condition the folder can decide, which is what makes a
    /// guard's branch unreachable.
    fn const_bool(&self, expr: &TExpr) -> Option<bool> {
        match &expr.kind {
            TExprKind::Bool(value) => Some(*value),
            TExprKind::Local(id) => self.bools.get(*id as usize).copied().flatten(),
            TExprKind::Block(block) if block.stmts.is_empty() => {
                self.const_bool(block.tail.as_ref()?)
            }
            TExprKind::Unary(UnOp::Not, inner) => self.const_bool(inner).map(|value| !value),
            TExprKind::Binary(op, left, right) => match op {
                BinOp::And => match (self.const_bool(left), self.const_bool(right)) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (Some(true), Some(true)) => Some(true),
                    _ => None,
                },
                BinOp::Or => match (self.const_bool(left), self.const_bool(right)) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                },
                BinOp::Eq => Some(self.const_value(left)? == self.const_value(right)?),
                BinOp::Ne => Some(self.const_value(left)? != self.const_value(right)?),
                BinOp::Lt => Some(self.const_value(left)? < self.const_value(right)?),
                BinOp::Le => Some(self.const_value(left)? <= self.const_value(right)?),
                BinOp::Gt => Some(self.const_value(left)? > self.const_value(right)?),
                BinOp::Ge => Some(self.const_value(left)? >= self.const_value(right)?),
                _ => None,
            },
            _ => None,
        }
    }

    /// The value of an integer constant expression, as far as this compiler
    /// folds one: a literal, a negated literal, an immutable binding whose
    /// initialiser folded, and arithmetic over those.
    fn const_value(&self, expr: &TExpr) -> Option<i128> {
        match &expr.kind {
            TExprKind::Int(value) => Some(*value),
            TExprKind::Unary(UnOp::Neg, inner) => self.const_value(inner).and_then(i128::checked_neg),
            TExprKind::Local(id) => self.values.get(*id as usize).copied().flatten(),
            // `{ a }` is `a`: a block that binds nothing is its tail.
            TExprKind::Block(block) if block.stmts.is_empty() => {
                self.const_value(block.tail.as_ref()?)
            }
            TExprKind::Binary(op, left, right) => {
                let lhs = self.const_value(left)?;
                let rhs = self.const_value(right)?;
                match op {
                    BinOp::Add => lhs.checked_add(rhs),
                    BinOp::Sub => lhs.checked_sub(rhs),
                    BinOp::Mul => lhs.checked_mul(rhs),
                    BinOp::Div if rhs != 0 => lhs.checked_div(rhs),
                    BinOp::Rem if rhs != 0 => lhs.checked_rem(rhs),
                    BinOp::BitAnd => Some(lhs & rhs),
                    BinOp::BitOr => Some(lhs | rhs),
                    BinOp::BitXor => Some(lhs ^ rhs),
                    BinOp::Shl if (0..128).contains(&rhs) => lhs.checked_shl(rhs as u32),
                    BinOp::Shr if (0..128).contains(&rhs) => lhs.checked_shr(rhs as u32),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn block(&mut self, block: &mut TBlock) {
        let outer = self.reachable;
        for stmt in &mut block.stmts {
            match stmt {
                TStmt::Let { local, init } => {
                    // A `let x;` has no initializer to fold: its value arrives
                    // with an assignment, and an assignment is not a constant.
                    self.values[*local as usize] = None;
                    self.bools[*local as usize] = None;
                    let Some(init) = init else { continue };
                    self.expr(init, false);
                    let known = match self.mutable[*local as usize] {
                        true => None,
                        false => self.const_value(init),
                    };
                    self.values[*local as usize] = known;
                    let truth = match self.mutable[*local as usize] {
                        true => None,
                        false => self.const_bool(init),
                    };
                    self.bools[*local as usize] = truth;
                    if self.diverges(init) {
                        // A statement that diverges (`return`, `break`, a call to
                        // a diverging tail) ends the run of code that can execute.
                        self.reachable = false;
                    }
                }
                // A pattern binding's names hold whatever the pattern read out
                // of the value, which is not a constant this folder knows.
                TStmt::LetPat { pattern, init, otherwise } => {
                    self.expr(init, false);
                    for local in pattern_locals(pattern) {
                        self.values[local as usize] = None;
                        self.bools[local as usize] = None;
                    }
                    // The clause runs only when the pattern fails, so a pattern
                    // that covers every value reaches none of it: rustc folds the
                    // block away with the arm it cannot take, and a `10/0` in one
                    // is not a bug it reports. The walk still happens, so the types
                    // written inside the block settle; only the reporting stops.
                    if let Some(otherwise) = otherwise {
                        let outer = self.reachable;
                        let ty = self.representative(init.ty);
                        if covers_every_value(self.res, pattern, ty) {
                            self.reachable = false;
                        }
                        self.expr(otherwise, false);
                        self.reachable = outer;
                    }
                    if self.diverges(init) {
                        self.reachable = false;
                    }
                }
                TStmt::Expr(expr) => {
                    self.expr(expr, false);
                    if self.diverges(expr) {
                        self.reachable = false;
                    }
                }
            }
        }
        if let Some(tail) = &mut block.tail {
            self.expr(tail, false);
        }
        block.ty = self.resolve(block.ty);
        self.reachable = outer;
    }

    fn expr(&mut self, expr: &mut TExpr, negated_literal: bool) {
        self.span = expr.span;
        expr.ty = self.resolve(expr.ty);
        // An array is a length, not a list: a repeat's count is held to
        // `MAX_REPEAT_LEN` where it is read and a written length to `MAX_ARRAY_LEN`
        // where it is written, so an array *value* — any array value, not only a
        // repeat's, since the type carries no provenance — is not measured again here
        // as a laid-out list of elements. That re-measure is what refused a
        // `[0u8; 524288]` local at its first read; what an array value costs is the
        // frame, and `native::lower` refuses an over-large one by name.
        let measured = !matches!(expr.ty, Ty::Array { .. });
        if measured && !self.reported_size && self.span != Span::DUMMY {
            // A value the body builds or passes is refused here, with its own
            // count at its own line, when no binding already carried it.
            let elements = laid_out_shape(self.res, &mut *self.store, expr.ty);
            if elements > busty_store::MAX_ARRAY_LEN {
                self.pending_instances.clear();
                self.report_instance(self.span, elements);
            }
        }
        match &mut expr.kind {
            TExprKind::Str(_) | TExprKind::Unit => {}
            TExprKind::Try { operand, .. } => self.expr(operand, false),
            TExprKind::Int(value) => {
                if negated_literal {
                    // `-128i8` is a negation of the literal 128: the range that
                    // matters is the negative one, and it is checked at the
                    // negation.
                    return;
                }
                let Ty::Int(int) = expr.ty else {
                    self.ok = false;
                    return;
                };
                // A 128-bit literal is a bit pattern: `u128` holds every one, and
                // `i128` holds the negative patterns only when a `-` in front of
                // the literal made them (`-170141183460469231731687303715884105728`
                // is `i128::MIN`; the same digits unsigned are out of range).
                let out_of_range = match int {
                    IntTy::U128 => false,
                    IntTy::I128 => *value < 0,
                    _ => !int.holds_literal(*value),
                };
                if out_of_range {
                    // The message prints the value the source wrote: a 128-bit one
                    // is carried as a bit pattern, so its magnitude is the unsigned
                    // reading of those bits.
                    let written = match int {
                        IntTy::I128 | IntTy::U128 => (*value as u128).to_string(),
                        _ => value.to_string(),
                    };
                    let message = format!("literal out of range for `{}`: {written}", int.name());
                    self.lint(self.lints.overflowing_literals, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                }
            }
            TExprKind::Float(value) => {
                // `1e400` is an infinity, which no `f32`/`f64` holds: rustc's
                // `overflowing_literals` refuses it, and without this the module
                // reached `llc`, which refused the constant instead.
                if !value.is_finite() {
                    let Ty::Float(float) = expr.ty else {
                        self.ok = false;
                        return;
                    };
                    let message = format!("literal out of range for `{}`: {value}", float.name());
                    self.lint(self.lints.overflowing_literals, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                }
            }
            TExprKind::Break => {}
            TExprKind::Continue => {}
            TExprKind::Bool(_) | TExprKind::Local(_) => {}
            TExprKind::Str(_) | TExprKind::Unit => {}
            // A function item's type is its own and a coercion's is the pointer it
            // became; the value they name needs no further checking.
            TExprKind::FnItem(_) => {}
            TExprKind::BoxNew(inner) => self.expr(inner, false),
            TExprKind::BoxTake { .. } => {}
            TExprKind::CoerceFnPtr(inner) => self.expr(inner, false),
            TExprKind::CallValue { callee, args } => {
                self.expr(callee, false);
                for arg in args {
                    self.expr(arg, false);
                }
            }
            // The trait object's table is built here, where the concrete type has
            // settled: inside a generic body `C` is still a parameter while the
            // body is checked, and a vtable is a fact about the instantiation.
            TExprKind::MakeDyn { value, trait_def, vtable } => {
                self.expr(value, false);
                let concrete = match value.ty {
                    Ty::Box(id) => self.store.pointee_of(id).unwrap_or(Ty::Unit),
                    Ty::Ref { def, .. } => Ty::Adt(def),
                    other => other,
                };
                *vtable = self.build_vtable(*trait_def, concrete, expr.span);
            }
            TExprKind::DynCall { receiver, args, .. } => {
                self.expr(receiver, false);
                for arg in args {
                    self.expr(arg, false);
                }
            }
            // A panic has no operand a type reaches: its message is static text.
            TExprKind::Panic { .. } => {}
            TExprKind::Intrinsic { receiver, args, .. } => {
                if let Some(receiver) = receiver {
                    self.expr(receiver, false);
                }
                for arg in args {
                    self.expr(arg, false);
                }
            }
            TExprKind::Closure { captures, .. } => {
                for init in captures.iter_mut() {
                    let _ = init;
                }
            }
            TExprKind::Unary(UnOp::Neg, inner) => {
                if let TExprKind::Int(value) = &inner.kind {
                    // `-i128::MIN` is `i128::MIN` itself (two's complement), and it
                    // is the one negation a 128-bit literal may take that does not
                    // fit the positive range.
                    let negated = value.checked_neg().unwrap_or(*value);
                    if let Ty::Int(int) = expr.ty {
                        if !int.signed() {
                            // `-1` in a `u8` is rustc's E0600, the same refusal a
                            // negated `u8` variable gets: the fold to a negative
                            // literal hid the operator behind a range error.
                            self.diags.error(
                                Code::BAD_UNARY_OPERAND,
                                expr.span,
                                format!("cannot apply unary operator `-` to type `{}`", int.name()),
                            );
                            self.ok = false;
                            return;
                        }
                        // The literal's own magnitude is what must fit: `-128i8`
                        // is the negation of 128, and the negative range has room
                        // for one more than the positive one. At 128 bits the
                        // magnitude is the pattern's own bits, so only 2^127
                        // (already `i128::MIN`) is a negation `i128` holds.
                        let magnitude_fits = match int {
                            IntTy::I128 => *value >= 0 || *value == i128::MIN,
                            IntTy::U128 => true,
                            _ => negated >= int.min() && negated <= int.max(),
                        };
                        if !magnitude_fits {
                            let message = format!("literal out of range for `{}`: {negated}", int.name());
                            self.lint(self.lints.overflowing_literals, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                        }
                    }
                    inner.ty = expr.ty;
                    return;
                }
                // The same check for a negation whose operand is not written as a
                // literal: `let a: i8 = -128; -a` is rustc's `arithmetic_overflow`,
                // and this build folded it and printed `-128`.
                if self.reachable {
                    if let (Some(value), Ty::Int(int)) = (self.const_value(inner), expr.ty) {
                        let negated = value.checked_neg();
                        let out_of_range = match negated {
                            None => true,
                            Some(value) => value < int.min() || value > int.max(),
                        };
                        if out_of_range {
                            let message = format!("this arithmetic operation will overflow `{}`", int.name());
                            self.lint(self.lints.arithmetic_overflow, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                        }
                    }
                }
                self.expr(inner, false);
            }
            TExprKind::Unary(_, inner) => self.expr(inner, false),
            TExprKind::Binary(op, left, right) => {
                self.expr(left, false);
                self.expr(right, false);
                // Constant folding of the literal subset, for the two errors rustc
                // reports at compile time and this build would otherwise wrap or
                // trap at run time: `127i8 + 1` and `1 / 0`. Both are refusals
                // here, so neither is a program that silently means something else.
                if self.reachable && matches!(expr.ty, Ty::Int(_)) {
                    if let (Some(lhs), Some(rhs)) = (self.const_value(left), self.const_value(right)) {
                        match op {
                            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                                let folded = match op {
                                    BinOp::Add => lhs.checked_add(rhs),
                                    BinOp::Sub => lhs.checked_sub(rhs),
                                    _ => lhs.checked_mul(rhs),
                                };
                                let Ty::Int(int) = expr.ty else { unreachable!() };
                                // At 128 bits a value is a bit pattern, and the
                                // `i128` a fold answers with is exact only for the
                                // signed width: a `u128` fold that crosses the sign
                                // bit is not an overflow, and `i128`'s checked
                                // arithmetic is its own range check.
                                let out_of_range = match (int, folded) {
                                    (IntTy::U128, _) => false,
                                    (IntTy::I128, value) => value.is_none(),
                                    (_, None) => true,
                                    (_, Some(value)) => !int.holds_literal(value),
                                };
                                if out_of_range {
                                    let message = format!("this arithmetic operation will overflow `{}`", int.name());
                                    self.lint(self.lints.arithmetic_overflow, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                                }
                            }
                            BinOp::Shl | BinOp::Shr => {
                                let Ty::Int(int) = expr.ty else { unreachable!() };
                                // rustc refuses a constant shift at or past the
                                // width (`6u8 << 9`) as arithmetic_overflow; this
                                // build wraps the count instead, so the refusal is
                                // the only place the two agree.
                                if rhs >= i128::from(int.bits()) || rhs < 0 {
                                    let message = format!(
                                        "this arithmetic operation will overflow `{}`: a shift by {rhs}",
                                        int.name()
                                    );
                                    self.lint(self.lints.arithmetic_overflow, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                                }
                            }
                            BinOp::Div | BinOp::Rem => {
                                let Ty::Int(int) = expr.ty else { unreachable!() };
                                if rhs == 0 {
                                    self.lint(
                                        self.lints.unconditional_panic,
                                        Code::LITERAL_OUT_OF_RANGE,
                                        expr.span,
                                        "this operation will panic at runtime: a constant is divided by zero".to_owned(),
                                    );
                                } else if lhs == int.min() && rhs == -1 {
                                    // The one quotient and remainder that do not
                                    // fit: rustc's `unconditional_panic`, and
                                    // here the CPU's SIGFPE at run time.
                                    let message = format!(
                                        "this operation will panic at runtime: `{}::MIN {} -1` overflows",
                                        int.name(),
                                        op.symbol()
                                    );
                                    self.lint(self.lints.unconditional_panic, Code::LITERAL_OUT_OF_RANGE, expr.span, message);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            TExprKind::Call { callee, inst, args } => {
                self.instantiate_callee(callee, inst, expr.span);
                for arg in args {
                    self.expr(arg, false);
                }
            }
            TExprKind::Assign { value, .. } => self.expr(value, false),
            TExprKind::Read { .. } | TExprKind::Borrow { .. } | TExprKind::MakeSlice { .. } => {}
            TExprKind::Len(receiver) => self.expr(receiver, false),
            TExprKind::Array(elements) | TExprKind::Tuple(elements) => {
                for element in elements.iter_mut() {
                    self.expr(element, false);
                }
            }
            TExprKind::Repeat { value, .. } => self.expr(value, false),
            TExprKind::Index { index, .. } => self.expr(index, false),
            TExprKind::IndexAssign { index, value, .. } => {
                self.expr(index, false);
                self.expr(value, false);
            }
            TExprKind::SliceRange { start, end, .. } => {
                if let Some(start) = start {
                    self.expr(start, false);
                }
                if let Some(end) = end {
                    self.expr(end, false);
                }
            }
            TExprKind::ForRange { start, end, body, .. } => {
                self.expr(start, false);
                self.expr(end, false);
                self.block(body);
            }
            TExprKind::StrAsBytes(inner) => self.expr(inner, false),
            TExprKind::StringNew => {}
            TExprKind::StringFrom(inner) => self.expr(inner, false),
            TExprKind::StringPushStr { value, .. } | TExprKind::StringPushChar { value, .. } => {
                self.expr(value, false)
            }
            TExprKind::StringAdd { value, bytes } => {
                self.expr(value, false);
                self.expr(bytes, false);
            }
            TExprKind::StringView { .. } => {}
            TExprKind::StrViewOf { value, .. } => self.expr(value, false),
            TExprKind::ForChars { string, body, .. } => {
                self.expr(string, false);
                self.block(body);
            }
            TExprKind::ForSlice { slice, body, .. } => {
                self.expr(slice, false);
                self.block(body);
            }
            TExprKind::ForReadDir { iter, result, body, .. } => {
                self.expr(iter, false);
                *result = self.resolve(*result);
                self.block(body);
            }
            TExprKind::ForSplit { split, body, .. } => {
                self.expr(split, false);
                self.block(body);
            }
            TExprKind::VecNew { capacity, .. } => {
                if let Some(capacity) = capacity.as_mut() {
                    self.expr(capacity, false);
                }
            }
            TExprKind::VecLit { items, repeat, .. } => {
                for item in items {
                    self.expr(item, false);
                }
                if let Some(repeat) = repeat.as_mut() {
                    self.expr(repeat, false);
                }
            }
            TExprKind::VecPush { value, .. } => self.expr(value, false),
            TExprKind::Capacity(value) | TExprKind::VecPop(value) => self.expr(value, false),
            TExprKind::OptionTag { value, .. } => self.expr(value, false),
            TExprKind::StrSplit { value, sep } => {
                self.expr(value, false);
                self.expr(sep, false);
            }
            // `"12".parse()` with nothing naming the width is rustc's E0284, not a
            // silent `i32`: `FromStr`'s parameter has no fallback there, and a
            // fallback here would compile a program rustc refuses.
            TExprKind::StrParse { value, width } => {
                if self.vars.get(*width as usize).and_then(|cell| cell.bound).is_none() {
                    self.diags.error(
                        Code::TYPE_MUST_BE_KNOWN,
                        expr.span,
                        "type annotations needed: this `parse` answers whichever integer the place it goes to needs, and nothing here names one",
                    );
                    self.ok = false;
                }
                self.expr(value, false)
            }
            TExprKind::TryOption { operand: value }
            | TExprKind::Ok { value }
            | TExprKind::OptionUnwrap { value } => self.expr(value, false),
            TExprKind::OptionEq { left, right, .. } => {
                self.expr(left, false);
                self.expr(right, false);
            }
            TExprKind::VecClear(_) | TExprKind::Char(_) | TExprKind::Str(_) | TExprKind::None { .. } => {}
            TExprKind::Some(value) => self.expr(value, false),
            TExprKind::OptionUnwrapOr { option, default } => {
                self.expr(option, false);
                self.expr(default, false);
            }
            TExprKind::OptionUnwrapOrElse { option, closure } => {
                self.expr(option, false);
                self.expr(closure, false);
            }
            TExprKind::OptionFilter { option, predicate } => {
                self.expr(option, false);
                self.expr(predicate, false);
            }
            TExprKind::OptionMap { option, f } => {
                self.expr(option, false);
                self.expr(f, false);
            }
            TExprKind::ResultMap { value, f } | TExprKind::ResultMapErr { value, f } => {
                self.expr(value, false);
                self.expr(f, false);
            }
            TExprKind::OptionAndThen { option, f } => { self.expr(option, false); self.expr(f, false); }
            TExprKind::OptionOkOr { option, err } => { self.expr(option, false); self.expr(err, false); }
            TExprKind::ResultAndThen { value, f } | TExprKind::ResultUnwrapOrElse { value, f } => {
                self.expr(value, false); self.expr(f, false);
            }
            TExprKind::StrTrim(inner) | TExprKind::CowIntoOwned(inner) => self.expr(inner, false),
            TExprKind::StrTest { base, pat, .. } => { self.expr(base, false); self.expr(pat, false); }
            TExprKind::VecExtend { other, .. } => self.expr(other, false),
            TExprKind::VecSort { .. } => {}
            TExprKind::StrReplace { base, from, to } => {
                self.expr(base, false);
                self.expr(from, false);
                self.expr(to, false);
            }
            TExprKind::StrToString(inner) | TExprKind::FloatMethod { value: inner, .. } | TExprKind::FloatFromBits { value: inner, .. } => self.expr(inner, false),
            TExprKind::CatchUnwind { f, .. } => self.expr(f, false),
            TExprKind::BTreeNew { .. } => {}
            TExprKind::BTreeInsert { map, key, value, .. } => {
                // the map place itself carries no expression to finalize
                self.expr(key, false);
                self.expr(value, false);
            }
            TExprKind::BTreeGet { map, key, .. } | TExprKind::BTreeContains { map, key, .. } | TExprKind::BTreeRemove { map, key, .. } => {
                // the map place itself carries no expression to finalize
                self.expr(key, false);
            }
            TExprKind::BTreeLen(inner) => self.expr(inner, false),
            TExprKind::BTreeEntryNew { map, key, .. } => {
                // the map place itself carries no expression to finalize
                self.expr(key, false);
            }
            TExprKind::BTreeOrInsert { entry, value } => {
                self.expr(entry, false);
                self.expr(value, false);
            }
            TExprKind::BTreeIter { .. } => {}
            TExprKind::CowView { value } => self.expr(value, false),
            TExprKind::OptionIntoIter { option } => self.expr(option, false),
            TExprKind::VecChain { first, second } => {
                self.expr(first, false);
                self.expr(second, false);
            }
            TExprKind::VecOnce { value } => self.expr(value, false),
            TExprKind::VecNext(value) => self.expr(value, false),
            TExprKind::ForVec { vec, body, .. } => {
                self.expr(vec, false);
                self.block(body);
            }
            TExprKind::MapNew { .. } => {}
            TExprKind::MapInsert { key, value, .. } => {
                self.expr(key, false);
                self.expr(value, false);
            }
            TExprKind::MapGet { key, .. } | TExprKind::MapContains { key, .. } | TExprKind::MapRemove { key, .. } => {
                self.expr(key, false);
            }
            TExprKind::MapLen(inner) => self.expr(inner, false),
            TExprKind::MapEntryNew { key, entry, .. } => {
                self.expr(key, false);
                *entry = self.resolve(*entry);
            }
            TExprKind::MapOrInsert { entry, value } => {
                self.expr(entry, false);
                self.expr(value, false);
            }
            TExprKind::MapIter { .. } => {}
            TExprKind::ForMap { map, body, .. } => {
                self.expr(map, false);
                self.block(body);
            }
            TExprKind::ForBTree { map, body, .. } => {
                self.expr(map, false);
                self.block(body);
            }
            TExprKind::BTreeNew { key, value } => {
                *key = self.resolve(*key);
                *value = self.resolve(*value);
            }
            TExprKind::BTreeEntryNew { key, entry, .. } => {
                self.expr(key, false);
                *entry = self.resolve(*entry);
            }
            TExprKind::ReadField { base, .. } | TExprKind::DerefRead { base, .. } => self.expr(base, false),
            TExprKind::Struct { def, inst, fields, .. } => {
                if !inst.is_empty() {
                    let args: Vec<Ty> = inst.iter().map(|arg| self.resolve(*arg)).collect();
                    match self.res.instantiate(self.store, *def, &args) {
                        Some(clone) => *def = clone,
                        None => {
                            busty_resolve::report_instantiation_failure(self.store, self.res, *def, expr.span, self.diags);
                            self.ok = false;
                        }
                    }
                    inst.clear();
                }
                for field in fields {
                    self.expr(field, false);
                }
            }
            TExprKind::MethodCall { callee, inst, receiver, args, .. } => {
                self.instantiate_callee(callee, inst, expr.span);
                self.expr(receiver, false);
                for arg in args {
                    self.expr(arg, false);
                }
            }
            TExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee, false);
                let scrutinee_ty = scrutinee.ty;
                let outer = self.reachable;
                for arm in arms {
                    self.reachable = outer;
                    // A literal pattern whose scrutinee was still an inference
                    // variable at check time is range-checked here, where the type
                    // it resolved to is known: rustc's `overflowing_literals` is a
                    // deny-by-default error.
                    if let TPat::Int { value, span } = &arm.pattern {
                        if let Ty::Int(int) = self.representative(scrutinee_ty) {
                            if *value < int.min() || *value > int.max() {
                                let message = format!("literal out of range for `{}`: {value}", int.name());
                                self.lint(self.lints.overflowing_literals, Code::LITERAL_OUT_OF_RANGE, *span, message);
                            }
                        }
                    }
                    self.expr(&mut arm.body, false);
                }
                self.reachable = outer;
            }
            TExprKind::If { cond, then, otherwise } => {
                self.expr(cond, false);
                let outer = self.reachable;
                let guard = self.const_bool(cond);
                // A branch the guard excludes cannot run, so an overflow inside it
                // is not a program that would panic: rustc's lints follow
                // reachability. Reachability is restored before each branch, or a
                // guard that excluded the `then` arm would silence the `else` too.
                self.reachable = outer && guard != Some(false);
                self.block(then);
                let then_diverges = self.block_diverges(then);
                let has_else = otherwise.is_some();
                let mut else_diverges = false;
                if let Some(branch) = otherwise {
                    self.reachable = outer && guard != Some(true);
                    self.expr(branch, false);
                    else_diverges = self.diverges(branch);
                }
                // What can run after the `if` is decided by the branch that runs,
                // never by the guard alone: a constant-true guard whose `then` arm
                // finishes leaves the code after it reachable (`if true { … } else
                // { unreachable }`), and a constant-false one leaves it to the
                // `else`. A guard that is not a constant leaves both branches, so
                // the code after runs unless both of them diverge.
                self.reachable = match (guard, has_else) {
                    (Some(true), _) => outer && !then_diverges,
                    (Some(false), true) => outer && !else_diverges,
                    (Some(false), false) => outer,
                    (None, true) => outer && !(then_diverges && else_diverges),
                    (None, false) => outer,
                };
            }
            TExprKind::While { cond, body } => {
                self.expr(cond, false);
                let outer = self.reachable;
                let guard = self.const_bool(cond);
                if guard == Some(false) {
                    self.reachable = false;
                }
                self.block(body);
                let leaves = self.block_breaks(body);
                self.reachable = outer;
                if guard == Some(true) && !leaves {
                    // `while true { }` with no `break` never completes, so what
                    // follows it cannot run and rustc's lints do not fire there.
                    self.reachable = false;
                }
            }
            TExprKind::Loop { body } => {
                let outer = self.reachable;
                self.block(body);
                if !self.block_breaks(body) {
                    self.reachable = false;
                } else {
                    self.reachable = outer;
                }
            }
            TExprKind::Block(block) => self.block(block),
            TExprKind::Return(value) => {
                if let Some(value) = value {
                    self.expr(value, false);
                }
            }
            TExprKind::Deref(inner) => self.expr(inner, false),
            TExprKind::DerefAssign { ptr, value } => {
                self.expr(ptr, false);
                self.expr(value, false);
            }
            TExprKind::Cast { value, .. } | TExprKind::TempRef { value, .. } => self.expr(value, false),
            TExprKind::SliceGet { index, .. } | TExprKind::IndexRef { index, .. } => self.expr(index, false),
            TExprKind::SliceDataPtr { value } => self.expr(value, false),
            TExprKind::UnwrapOr { value, default } => {
                self.expr(value, false);
                self.expr(default, false);
            }
            TExprKind::IntMethod { value, arg, .. } => {
                self.expr(value, false);
                if let Some(arg) = arg {
                    self.expr(arg, false);
                }
            }
            TExprKind::PtrOffset { value, count } => {
                self.expr(value, false);
                self.expr(count, false);
            }
            TExprKind::PtrCopy { src, dst, count, .. } => {
                self.expr(src, false);
                self.expr(dst, false);
                self.expr(count, false);
            }
            TExprKind::Fmt { target, parts } => {
                if let TFmtTarget::Writer(writer) = target {
                    self.expr(writer, false);
                }
                for part in parts.iter_mut() {
                    match part {
                        TFmtPart::Lit(_) => {}
                        TFmtPart::Int { expr, .. }
                        | TFmtPart::Bool(expr)
                        | TFmtPart::Str(expr)
                        | TFmtPart::StrDebug(expr)
                        | TFmtPart::OwnedStr { expr, .. }
                        | TFmtPart::StringValue { expr, .. }
                        | TFmtPart::Dyn { expr, .. }
                        | TFmtPart::Float { expr, .. }
                        | TFmtPart::ResultDbg { expr, .. }
                        | TFmtPart::OptionDbg { expr, .. } | TFmtPart::VecDbg { expr, .. } | TFmtPart::Ptr(expr) => self.expr(expr, false),
                        TFmtPart::Call { callee, inst, expr: arg, ret } => {
                            self.instantiate_callee(callee, inst, arg.span);
                            let span = arg.span;
                            *ret = self.concrete(*ret, span);
                            self.expr(arg, false);
                        }
                    }
                }
            }
        }
    }
}


/// The span a diagnostic about a pattern points at: the pattern's own, or its
/// first element's when the pattern is a tuple (a tuple pattern has no span of its
/// own in this tree).

/// Whether a field chain bottoms out in an index (`a[0].b`): a place this build's
/// tree does not carry.
fn reaches_index(expr: &ExprTree) -> bool {
    let mut cursor = expr;
    while let ExprKind::Field(payload) = &cursor.kind {
        cursor = &payload.base;
    }
    matches!(cursor.kind, ExprKind::Index { .. })
}

/// A place as the source wrote it, for a diagnostic.
/// The def a reference points at, when it points at one.
/// What makes an expression not a constant value: a call, a method call, a
/// control-flow statement, or a `Vec`. `None` means it is one — a literal, a
/// constructor, an array, or arithmetic over them — which is all this build's
/// constants can be.
/// Whether a folded value fits `int`'s width and signedness. A value that does not
/// is left to the initialiser's own check, which reports it where the source wrote
/// the literal rather than at the fold.
fn fits_int(int: busty_store::IntTy, value: i128) -> bool {
    let bits = int.bits();
    if int.signed() {
        if bits >= 128 {
            return true;
        }
        let bound = 1i128 << (bits - 1);
        (-bound..bound).contains(&value)
    } else {
        value >= 0 && (bits >= 128 || (value as u128) < (1u128 << bits))
    }
}

fn not_constant(expr: &TExpr) -> Option<&'static str> {
    match &expr.kind {
        TExprKind::Int(_)
        | TExprKind::Float(_)
        | TExprKind::Bool(_)
        | TExprKind::Char(_)
        | TExprKind::Str(_)
        | TExprKind::Local(_)
        | TExprKind::Read { .. }
        | TExprKind::ReadField { .. }
        | TExprKind::Unit
        | TExprKind::None { .. } => None,
        TExprKind::Unary(_, inner) | TExprKind::Some(inner) => not_constant(inner),
        TExprKind::Binary(_, left, right) => not_constant(left).or_else(|| not_constant(right)),
        TExprKind::Array(elements) | TExprKind::Tuple(elements) => elements.iter().find_map(not_constant),
        TExprKind::Repeat { value, .. } => not_constant(value),
        // An index into a constant's array is a constant expression, and the
        // bound is checked when the value is built.
        TExprKind::Index { index, .. } => not_constant(index),
        TExprKind::Struct { fields, .. } => fields.iter().find_map(not_constant),
        TExprKind::Call { .. } => Some("a call"),
        TExprKind::CallValue { .. } => Some("a call"),
        TExprKind::MethodCall { .. } => Some("a method call"),
        TExprKind::Fmt { .. } => Some("a format call"),
        TExprKind::Closure { .. } => Some("a closure"),
        // `Vec::new()` allocates nothing, so a constant that makes one carries no
        // bytes to promote and building it where it is read is the same value rustc
        // builds at the constant. Every other `Vec` shape grows or reads a buffer.
        TExprKind::VecNew { .. } => None,
        TExprKind::VecLit { .. } => Some("a `vec!`"),
        TExprKind::VecPush { .. } | TExprKind::Capacity(_) | TExprKind::VecPop(_) => Some("a `Vec`"),
        _ => Some("an expression that is not a constant"),
    }
}

/// Every one-segment path a body writes, which is the set of names its constant
/// reads can come from. A name that is a local shadows a constant of the same
/// spelling, which [`Checker::preset_const`] checks before it reads one.
trait Names {
    fn collect(&self, out: &mut Vec<String>);
}

fn collect_path_names<T: Names>(thing: &T, out: &mut Vec<String>) {
    thing.collect(out);
}

impl Names for BodyTree {
    fn collect(&self, out: &mut Vec<String>) {
        for stmt in &self.stmts {
            stmt.collect(out);
        }
        if let Some(tail) = &self.tail {
            tail.collect(out);
        }
    }
}

impl Names for StmtTree {
    fn collect(&self, out: &mut Vec<String>) {
        match &self.form {
            StmtForm::Let(payload) => {
                let LetStmt { init, .. } = &**payload;
{
                if let Some(init) = init {
                    init.collect(out);
                }
            }
            }
            StmtForm::LetPat(payload) => {
                let LetPatStmt { init, otherwise, .. } = &**payload;
{
                init.collect(out);
                if let Some(otherwise) = otherwise {
                    otherwise.collect(out);
                }
            }
            }
            StmtForm::Expr(expr) => expr.collect(out),
            StmtForm::Use(leaves) => {
                for leaf in leaves {
                    out.extend(leaf.segments.iter().cloned());
                    if let Some(alias) = &leaf.alias {
                        out.push(alias.clone());
                    }
                }
            }
            StmtForm::Unsupported(_) => {}
        }
    }
}

impl Names for ExprTree {
    fn collect(&self, out: &mut Vec<String>) {
        match &self.kind {
            ExprKind::Path(payload) if payload.segments.len() == 1 => out.push(payload.segments[0].clone()),
            // A qualified path may name another module's constant; the join keeps
            // it apart from the bare names.
            ExprKind::Path(payload) => {
                let PathExpr { segments, .. } = &**payload;
out.push(segments.join("::"))
            },
            // A panic's message is static text: it names no name to collect, and a
            // qualified path names a type and an item rather than a local.
            // A byte-string literal names nothing: its bytes are the value.
            ExprKind::ByteStr(_) => {}
            ExprKind::Panic { .. }
            | ExprKind::QualifiedPath(_)
            | ExprKind::Path(_)
            | ExprKind::Int { .. }
            | ExprKind::Float { .. }
            | ExprKind::Bool(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Break
            | ExprKind::Continue
            | ExprKind::Range { .. }
            | ExprKind::Unsupported(_)
            | ExprKind::NotAValue => {
                if let ExprKind::Range { start, end, .. } = &self.kind {
                    if let Some(start) = start {
                        start.collect(out);
                    }
                    if let Some(end) = end {
                        end.collect(out);
                    }
                }
            }
            ExprKind::Unary(_, inner) | ExprKind::Ref { inner, .. } => inner.collect(out),
            ExprKind::Binary(_, left, right) => {
                left.collect(out);
                right.collect(out);
            }
            ExprKind::Call(payload) => {
                let CallExpr { args, .. } = &**payload;
args.iter().for_each(|arg| arg.collect(out))
            },
            ExprKind::Field(payload) => {
                let FieldExpr { base, .. } = &**payload;
base.collect(out)
            },
            ExprKind::StructLit(payload) => {
                let StructLitExpr { fields, .. } = &**payload;
fields.iter().for_each(|(_, value, _)| value.collect(out))
            },
            ExprKind::Array { elements } | ExprKind::Tuple(elements) => {
                elements.iter().for_each(|element| element.collect(out))
            }
            ExprKind::VecLit { elements, repeat } => {
                elements.iter().for_each(|element| element.collect(out));
                if let Some(count) = repeat {
                    count.collect(out);
                }
            }
            ExprKind::Repeat { value, .. } => value.collect(out),
            ExprKind::Index { base, index } => {
                base.collect(out);
                index.collect(out);
            }
            ExprKind::IndexAssign { base, index, value } => {
                base.collect(out);
                index.collect(out);
                value.collect(out);
            }
            // An `unsafe` block is a scope: the names it uses are its body's.
            ExprKind::Unsafe(inner) => inner.collect(out),
            ExprKind::Cast(payload) => {
                let CastExpr { value, .. } = &**payload;
value.collect(out)
            },
            ExprKind::DerefAssign { place, value } => {
                place.collect(out);
                value.collect(out);
            }
            ExprKind::For(payload) => {
                let ForExpr { iter, body, .. } = &**payload;
{
                iter.collect(out);
                body.collect(out);
            }
            }
            ExprKind::MethodCall(payload) => {
                let MethodCallExpr { receiver, name, args, .. } = &**payload;
{
                receiver.collect(out);
                args.iter().for_each(|arg| arg.collect(out));
            }
            }
            ExprKind::Closure(payload) => {
                let ClosureExpr { body, .. } = &**payload;
body.collect(out)
            },
            ExprKind::Match(payload) => {
                let MatchExpr { scrutinee, arms } = &**payload;
{
                scrutinee.collect(out);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        guard.collect(out);
                    }
                    arm.body.collect(out);
                }
            }
            }
            ExprKind::If(payload) => {
                let IfExpr { cond, then, otherwise } = &**payload;
{
                cond.collect(out);
                then.collect(out);
                if let Some(otherwise) = otherwise {
                    otherwise.collect(out);
                }
            }
            }
            ExprKind::While(payload) => {
                let WhileExpr { cond, body } = &**payload;
{
                cond.collect(out);
                body.collect(out);
            }
            }
            ExprKind::Loop(payload) => payload.body.collect(out),
            ExprKind::Block(body) => body.collect(out),
            ExprKind::Return(value) => {
                if let Some(value) = value {
                    value.collect(out);
                }
            }
            ExprKind::Try(value) => value.collect(out),
            ExprKind::Assign(payload) => {
                let AssignExpr { value, .. } = &**payload;
value.collect(out)
            },
            ExprKind::Macro(payload) => {
                let MacroExpr { args, .. } = &**payload;
args.iter().for_each(|arg| arg.collect(out))
            },
            // `println!`/`format!` after expansion: one expression per argument.
            ExprKind::Fmt(payload) => {
                let FmtExpr { pieces, .. } = &**payload;
{
                for piece in pieces {
                    if let busty_syntax::FmtPiece::Arg { expr, .. } = piece {
                        expr.collect(out);
                    }
                }
            }
            }
            ExprKind::Unit => {}
        }
    }
}

fn borrowed_pointee(ty: Ty) -> Option<DefId> {
    match ty {
        Ty::Ref { def, .. } => Some(def),
        _ => None,
    }
}

/// How a field read reads in a diagnostic: `b.inner`, or `….inner` when the base
/// is not a plain path.
fn field_text(base: &ExprTree, field: &FieldName) -> String {
    let base_text = match &base.kind {
        ExprKind::Path(payload) => {
            let PathExpr { segments, .. } = &**payload;
segments.join("::")
        },
        ExprKind::StructLit(payload) => {
            let StructLitExpr { path, .. } = &**payload;
path.join("::")
        },
        ExprKind::Call(payload) => {
            let CallExpr { callee, .. } = &**payload;
format!("{}()", callee.join("::"))
        },
        _ => "…".to_owned(),
    };
    format!("{base_text}.{}", field.describe())
}

fn write_text(place: &busty_syntax::PlaceTree) -> String {
    let mut text = place.base.clone();
    for _ in 0..place.derefs {
        text.insert(0, '*');
    }
    for field in &place.fields {
        text.push('.');
        text.push_str(&field.describe());
    }
    text
}

/// The elements a type lays out, for a pass holding `Resolution` but not a
/// `Checker`: an array's length times what its element holds, an ADT's fields
/// summed, and an instantiation measured through the fields its arguments give it.
fn laid_out_shape(res: &mut Resolution, store: &mut busty_store::Store, ty: Ty) -> u64 {
    match ty {
        Ty::Array { elem, len } => len.saturating_mul(laid_out_shape(res, store, elem.ty()).max(1)),
        Ty::App(id) => {
            let Some((def, args)) = res.apps.get(id as usize).map(|(d, a)| (*d, a.to_vec())) else { return 0 };
            let fields: Vec<Ty> = res
                .adt(def)
                .map(|adt| adt.variants.iter().flat_map(|variant| variant.fields.iter()).map(|field| field.ty).collect())
                .unwrap_or_default();
            let mut total = 0u64;
            for field in fields {
                let ty = res.subst_shape(store, field, &args);
                total = total.saturating_add(laid_out_shape(res, store, ty));
            }
            total
        }
        Ty::Adt(def) => {
            let fields: Vec<Ty> = res
                .adt(def)
                .map(|adt| adt.variants.iter().flat_map(|variant| variant.fields.iter()).map(|field| field.ty).collect())
                .unwrap_or_default();
            let mut total = 0u64;
            for field in fields {
                total = total.saturating_add(laid_out_shape(res, store, field));
            }
            total
        }
        _ => 0,
    }
}

