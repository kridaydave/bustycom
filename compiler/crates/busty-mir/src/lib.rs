//! MIR construction and borrow checking, one body at a time.
//!
//! This is where the largest single term in rustc's 1M-line peak goes away. The
//! measured window is 2,018.7 MB (33.1% of the 6,093.5 MB resident when codegen
//! starts), and it is **at least 97.5% body storage**: the 250,000-line fixture
//! with references removed differs from the lending one by 10.1 MB against a
//! 9.0 MB rep spread (`experiments/mir-split`). One body measured 12.4 kB, 33.9 kB
//! and 201.1 kB across the ladder's shapes, so a pipeline that builds a body,
//! checks it, emits it and drops it holds the per-body constant and never the
//! window: ≥ 1,959 MB of the 2,018.7 MB is removed by residency, not by a flag.
//!
//! Borrow checking is per body for the same reason: the borrow state is at most
//! 2.5% of that window and is freed when the body's check ends.
//!
//! The MIR here is real: basic blocks with statements and terminators, locals with
//! their own types, operands, calls and branches. Control flow is structured —
//! `if`/`while`/`loop`/`break`/`continue` become `Switch`, `Goto` and `Return` —
//! and every expression is lowered through a temporary local, which is the shape
//! codegen's `alloca` per local consumes. What is *not* here is a place
//! projection: this language has no references, no fields and no indexing, so
//! every operand is a whole local or a constant, and the type checker refuses
//! anything that would need a projection before a body is built.

use busty_diag::Diags;
use busty_resolve::Resolution;
use busty_span::Footprint;
use busty_store::{BodyId, DefId, ElemTy, IntTy, Intrinsic, Prelude, Store, Ty};
use busty_syntax::{BinOp, FmtSpec, UnOp};
use busty_typeck::{CheckedBody, ElemEq, SliceTest, TArm, TBlock, TFmtPart, TFmtTarget, TExpr, TExprKind, TPat, TPlace, TProjection, TStmt};
pub use busty_typeck::FloatMethod;
pub use busty_typeck::IntMethod;

pub type Bb = u32;

/// One entry of a body's literal table.
///
/// The label codegen emits it under is a function of these bytes and this flag,
/// not of the body that holds the entry, so equal literals anywhere in the
/// program name one global and the linker merges them. That is what gives a
/// `static` one address: it is materialised per body, so two readers are two
/// bodies, and the address they compare must be the same one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Literal {
    /// The literal's bytes: a `&str`'s UTF-8, or a byte literal's exactly.
    pub bytes: Vec<u8>,
    /// Whether the emitted array carries a trailing NUL. A `&str` is printed with
    /// `%s`, which reads to a NUL, and the length it carries does not include it.
    /// A byte literal's array is exactly its bytes, which is what lets an interior
    /// NUL or a byte above `0x7f` survive the round trip.
    pub nul: bool,
}

impl Literal {
    /// A `&str` literal's text, emitted NUL-terminated.
    pub fn text(text: &str) -> Literal {
        Literal { bytes: text.as_bytes().to_vec(), nul: true }
    }

    /// A byte literal's bytes, emitted exactly as written.
    pub fn data(bytes: Vec<u8>) -> Literal {
        Literal { bytes, nul: false }
    }

    /// The bytes the emitted array holds: the literal's, then the NUL a `&str`
    /// needs.
    pub fn emitted(&self) -> impl Iterator<Item = u8> + '_ {
        self.bytes.iter().copied().chain(self.nul.then_some(0))
    }

    /// The global's name, `str.<128-bit digest of the emitted bytes>`. Two entries
    /// with equal bytes have one name, which is what lets the linker merge them;
    /// the digest is FNV-1a over the bytes it emits, and a collision would have to
    /// be found rather than stumbled into.
    pub fn label(&self) -> String {
        const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
        const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
        let mut hash = OFFSET;
        for byte in self.emitted() {
            hash ^= u128::from(byte);
            hash = hash.wrapping_mul(PRIME);
        }
        format!("str.{hash:032x}")
    }
}

/// One body's MIR: its locals, its blocks, and the literal table its operands
/// index (the `printf` formats a `println!` was lowered to, and the bytes of a
/// `b"…"`).
pub struct MirBody {
    pub owner: DefId,
    pub ret: Ty,
    /// One entry per local, parameters first. Index is the [`Local`]'s number.
    pub locals: Vec<Ty>,
    /// Each `static` this body names: the local that stands for it and the row of
    /// [`busty_store::Store::globals`] it stands for. The local has no frame slot;
    /// its place is the global's address, so codegen emits no `alloca` for it and
    /// every read and write through it reaches that one place.
    pub globals: Vec<(Local, u32)>,
    pub params: u32,
    pub blocks: Vec<BasicBlock>,
    pub literals: Vec<Literal>,
    /// The promoted constants this body reads: type and value, one row each, placed
    /// in read-only data by the emitter. A `const` has no storage of its own, so
    /// the value travels with the body that named it.
    pub consts: Vec<(Ty, busty_store::ConstData)>,
    /// What a panic unwinding through this frame releases, in the order it
    /// releases them: every *binding* whose value owns something, newest first,
    /// which is rustc's drop order, and every temporary a statement registered —
    /// one that carries a drop flag, so a path that never built it or already
    /// released it is skipped. `flag` is the drop flag that says whether the value
    /// is still there — a value moved out on the path that panicked is not — and a
    /// vector binding carries none because it has no flag: not every way a vector's
    /// buffer changes owner empties the words it came from, which is why the
    /// paragraph below is the vector's liveness test.
    ///
    /// A temporary with no flag is not here: its value is released where it is
    /// consumed, so a panic between its creation and its consumption leaks it —
    /// which `compiler/corpus/README.md` names, because the alternative is a
    /// release through a slot nothing has written.
    ///
    /// A vector is here only while the checker's own move record says the binding
    /// still owns its buffer. `for x in v` and `v = w` hand the three words to
    /// another owner by copying them and leaving this binding's copy stale, and the
    /// frame's return trusts that record instead of freeing the binding again; a
    /// free of the stale copy on the way out is a double free
    /// (`conformance/corpus/vec/drop_unwind_after_for.rs`).
    pub unwind: Vec<UnwindEntry>,
    /// Every statement that can end the process at run time — a bounds check, a
    /// division, a `panic!` — with the source expression it is. A frame names the
    /// place a reader has to open, and lowering is the only phase that knows it:
    /// the span is dropped from MIR once the statement is built, so a site that is
    /// not recorded here is a panic nothing can point at.
    pub panics: Vec<PanicSite>,
}

/// One statement a run-time check can end the process at, and the expression the
/// check belongs to.
///
/// `place` is the body's literal table entry holding `<file>:<line>:<col>`. The
/// builder records the span and leaves the text to the driver, the one phase
/// holding the file names and the line map.
#[derive(Clone, Copy, Debug)]
pub struct PanicSite {
    pub block: u32,
    pub stmt: u32,
    pub at: busty_span::Span,
    pub place: Option<u32>,
}

/// One local a panic releases, and the flag that says it is still live.
///
/// `from` is the cursor for a vector a by-value `for` was walking down: the
/// elements before it left the vector for the loop's binding, so the release that
/// unwinding runs is the tail's, not the whole live length's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnwindEntry {
    pub local: Local,
    pub flag: Option<Local>,
    pub from: Option<Local>,
}

#[derive(Default)]
pub struct BasicBlock {
    pub statements: Vec<Statement>,
    pub terminator: Option<Terminator>,
}

/// One projection out of a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Projection {
    /// Through a reference local or a reference field.
    Deref,
    /// A struct member, by its index in the ADT's LLVM struct. The type checker
    /// computed the index from the layout registration fixed, so a field cannot be
    /// at one position here and another in the object.
    Field(u32),
}

/// A place: a local, then the projections a read or a write walks.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub local: Local,
    pub projections: Vec<Projection>,
}

impl Place {
    /// The place a local alone names, which is what an rvalue that took a whole
    /// local now takes through a place.
    fn of(local: Local) -> Self {
        Place { local, projections: Vec::new() }
    }
}

/// A MIR statement: a value written into a local, or into a place.
#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
    Assign(Local, Rvalue),
    /// A write through one or more projections (`p.x = v`, `self.n = v`).
    Store { place: Place, value: Operand },
    /// Run the place's drop glue: the type's `Drop::drop`, its fields', and the
    /// `free` a `Box` owns. A type with no glue compiles to nothing, so this
    /// statement is always safe to emit and never needs the type's layout here.
    Drop(Place),
    // `from` is the release's own cursor for both `Clear` and `DropVec`: the index
    // of the first live element still the vector's, which the release advances
    // before each element's glue runs. A destructor that panics therefore leaves
    // the cursor past itself, and the frame's unwind walk resumes from there
    // instead of releasing the elements the loop had already given back. It is one
    // local per vector binding, written with the release's start — 0 for a whole
    // vector, the count a by-value `for` had taken — so every release of that
    // binding and its unwind entry read the same word.
    /// Release a box's allocation without running the pointee's glue: the value
    /// was moved out of it (`let p = *b;`) and a new binding owns it.
    FreeBox(Place),
    /// Empty the place's storage without running any glue. A field moved out of a
    /// value leaves a slot that no longer owns what the parent's glue would free,
    /// and zeroes are how a slot says so: a null buffer, a false tag, a null box.
    /// The value itself is the copy that took it.
    ///
    /// What this buys is the **normal** path: the parent's glue runs at the end of
    /// the scope over zeroes and releases nothing. The unwind path is not claimed
    /// here — this build aborts on a panic (`panic=abort`) and `catch_unwind` is a
    /// longjmp rather than a landing pad, so a frame-mate that unwinds through a cut
    /// cannot be built in this compiler and cannot be observed either way.
    Inert(Place),
    /// A write through an index (`a[i] = v`), bounds-checked the way a read is.
    StoreIndex { base: Place, index: Operand, value: Operand },
    /// `v.extend(o)`: every element of `o` pushed onto `v` in order.
    VecExtend { base: Place, other: Place },
    /// `v.sort()`: the live elements bubble-sorted in place, by the primitive's
    /// order or by the comparator `cmp` names.
    VecSort { base: Place, elem: ElemTy, cmp: Option<DefId> },
    /// `v.push(x)`: the value goes at the length, and the buffer is grown first
    /// when the length has caught the capacity. The growth policy is codegen's,
    /// because it is the one place that knows the element's size.
    Push { base: Place, value: Operand },
    /// `v.clear()`: the live elements' glue, then the length set to 0. The buffer
    /// stays, which is what makes a `clear`-then-`push` reuse it.
    Clear { base: Place, from: Local },
    /// `v.reserve(n)`: capacity for `n` more than the length. It grows through
    /// the same policy `push` does, which is the only place that knows the
    /// element's size.
    Reserve { base: Place, additional: Operand },
    /// `v.swap(i, j)`: the two elements exchange places, both bounds-checked.
    Swap { base: Place, i: Operand, j: Operand },
    /// `v.insert(i, x)`: every element from `i` on moves up one slot, `x` is
    /// written at `i`, and the length grows. The bound is `i <= len`, and the
    /// buffer grows through `push`'s policy first. `elem` is the vector's own
    /// element, which is the size the shift and the growth are counted in.
    Insert { base: Place, index: Operand, value: Operand, elem: ElemTy },
    /// `v.truncate(n)`: the elements from `n` on are released and the length
    /// becomes the smaller of `n` and the length. `from` is the binding's release
    /// cursor, written with `n` before the first element's glue runs: a destructor
    /// that panics leaves it past itself, so the frame's walk resumes there instead
    /// of freeing what the loop already freed.
    Truncate { base: Place, len: Operand, elem: ElemTy, from: Local },
    /// `v.dedup()`: a run of equal neighbours keeps its first element and
    /// releases the rest, and the survivors close up in place.
    Dedup { base: Place, elem: ElemTy },
    /// One element moved into another's slot: `v.retain`'s compaction step. The
    /// slot it lands in owns nothing — the element there was moved or released
    /// earlier in the walk — so nothing is dropped over, in either direction.
    ElementMove { base: Place, from: Operand, to: Operand, elem: ElemTy },
    /// One element released where it stands: `v.retain`'s other step. Its bytes
    /// stay in the buffer, past whatever length the walk has written.
    ElementDrop { base: Place, index: Operand, elem: ElemTy },
    /// `v.drain(..)`: every live element moves into `dest`, in order, and `base`'s
    /// length becomes zero with its buffer still its own. The destination's
    /// capacity is the source's length, taken before this statement runs.
    VecDrain { base: Place, dest: Place, elem: ElemTy },
    /// A vector's length written directly: the count a compaction keeps, so a
    /// destructor that panics leaves the vector describing the survivors alone.
    SetVecLen { base: Place, value: Operand },
    /// The end of a `Vec`'s life: the live elements' glue, then the buffer back to
    /// the allocator as it stands.
    DropVec { base: Place, from: Local },
    /// The end of an array's life from the release's cursor on: the elements a
    /// by-value `for` already took are the binding's, and the tail from `from` is
    /// still the array's. An array holds its elements in its own storage, so this
    /// is element glue and no `free` — unlike [`Statement::DropVec`], whose buffer
    /// is the block that goes back.
    DropArray { base: Place, from: Local },
    /// A `Vec` given up without running element glue — the halves of a `+` and
    /// `extend`, whose every element was moved out before the buffer goes.
    ReleaseVec { base: Place },
    /// A vector handed from one binding to another: the three words move and the
    /// place they came from is left empty. A plain copy would leave two owners of
    /// one buffer, and a frame that drops both frees it twice — which is what a
    /// `let w = v;` inside a branch did before this existed.
    MoveVec { from: Place, to: Local },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rvalue {
    Use(Operand),
    /// `T::NAME` on an open type parameter in a carried body: the instantiation
    /// resolves the concrete impl's constant into a literal.
    AssocConst { trait_def: DefId, name: String, self_ty: Ty, ty: Ty },
    /// `T::name` used as a function pointer on an open parameter: the
    /// instantiation resolves the bound trait's associated function to the
    /// concrete impl's address.
    AssocFn { trait_def: DefId, name: String, self_ty: Ty, ty: Ty },
    /// A place read: one projection or more.
    Read(Place),
    /// `&place` / `&mut place`: the address of a place, which is what a reference
    /// local holds.
    Borrow(Place),
    Binary(BinOp, Operand, Operand),
    Unary(UnOp, Operand),
    /// `*p`: the value at an address. The type this reads is the local's own, so
    /// codegen sizes the load from the destination and needs nothing else.
    Deref(Operand),
    /// `value as to`: one of the conversions [`crate`]'s checker admits.
    Cast { value: Operand, to: Ty },
    /// `base[index]` as an address, without the panic a read makes. `checked`
    /// produces the option's pair — a tag and a pointer — and the other form the
    /// pointer alone.
    ElementGet { base: Place, index: Operand, checked: bool },
    /// `o.unwrap_or(d)`: the payload when the tag is set, `d` otherwise.
    UnwrapOr { value: Operand, default: Operand },
    /// An integer's own method. `arg` is absent for the ones that take none.
    IntMethod { op: IntMethod, value: Operand, arg: Option<Operand>, arg2: Option<Operand> },
    /// `ptr.add(n)` / `ptr.offset(n)`: `n` elements on from the pointer.
    PtrOffset { value: Operand, count: Operand },
    /// `ptr::copy[_nonoverlapping](src, dst, count)`; `overlapping` is the
    /// `copy` spelling, whose regions may overlap.
    PtrCopy { src: Operand, dst: Operand, count: Operand, overlapping: bool },
    /// `ptr::write_bytes(dst, val, count)`: `count` elements of the pointee set
    /// to the byte `val`. The count is in elements, so the length handed to a
    /// `memset` is `count * size_of::<T>()` — the same scaling `PtrCopy` does,
    /// with a value in place of a source.
    PtrWriteBytes { dst: Operand, value: Operand, count: Operand },
    Call { callee: Callee, args: Vec<Operand> },
    /// Two elements compared by the runtime's one element rule —
    /// `busty_elem_eq(left, right, stride, kind)`, the comparison `[T] == [T]` and
    /// `Vec::dedup` already ask. Both operands are addresses: `left` the element's
    /// slot and `right` the needle's, so an element whose value is its bytes is
    /// compared without a second copy of the rule in the generated code.
    ElemEq { left: Operand, right: Operand, stride: u64, kind: u64 },
    /// A struct or enum value. `variant` is `Some` for an enum constructor, and
    /// `fields` are the payload in declaration order; codegen places each field
    /// with the layout, and writes the tag for an enum.
    Aggregate { variant: Option<u32>, fields: Vec<Operand> },
    /// Build a closure value out of its shim's address and the environment the
    /// creating body filled. `env` is `None` for a closure that captured nothing:
    /// there is no environment to point at, which is what lets that closure be a
    /// plain function pointer.
    Closure { id: u32, env: Option<Local> },
    /// The address a closure value carries, as a function pointer: the first of its
    /// two words.
    ClosureFnPtr(Operand),
    /// The `i32` tag of an enum value.
    Discriminant(Place),
    /// `Box::new(value)`: one allocation sized for the value, holding a copy of
    /// it. The result is the address, which is what a [`Ty::Box`] local holds.
    Heap(Operand),
    /// `Box::from(&[T])`: one allocation holding a copy of the slice's bytes, and
    /// the pair a [`Ty::BoxSlice`] local holds — its address beside its length.
    /// The block is sized `len * size_of::<T>()` at run time, so the length being
    /// copied is a word of the value rather than a constant of the type.
    BoxSliceFrom(Operand),
    /// A `Box<[T; N]>` where a `Box<[T]>` is wanted: the block's address the box
    /// already holds, beside the length its type fixes. Nothing is allocated,
    /// copied or freed — the pair is the block's one owner where the box was.
    BoxUnsize { value: Operand, len: u64 },
    /// `slice.to_vec()`: one block holding a copy of the slice's elements, as the
    /// block, length and capacity a `Vec<T>` is.
    VecFromSlice(Operand),
    /// A borrowed sequence (`&Vec<T>` / `&[T]`) as the vector of references its
    /// `IntoIterator` projection names.
    BorrowedElems(Operand),
    /// `CString::into_boxed_c_str(self)`: the payload's block beside its length
    /// *plus the terminator*, moved out of the `CString` — the pair a
    /// [`Ty::BoxUnsized`] local holds. The vector's own words are emptied in the
    /// same step, so the one block has one owner and no release runs over it.
    CStrBox(Place),
    /// `String::into_boxed_str(self)`: the buffer's address beside its live
    /// length — the pair a [`Ty::BoxStr`] local holds — moved out of the `String`
    /// without copying. The string's three words are emptied in the same step, so
    /// the one block has one owner and no release runs over it.
    StrBox(Place),
    VecBox(Place),
    /// `String::into_bytes(self)`: the string's three words — buffer, length,
    /// capacity — are the three words a `Vec<u8>` is, moved out where they sit.
    /// The string's header is emptied in the same step so the buffer has one
    /// owner and nothing is copied.
    StrIntoBytes(Place),
    /// `&CString` where a `&CStr` is wanted: the payload's block beside its length
    /// *plus the terminator* — the pair a `&CStr` local holds — read off a
    /// `CString` that keeps its vector. The same words `CStrBox` builds, with
    /// nothing emptied: the `CString` still owns its block.
    CStrRef(Place),
    /// `CStr::to_bytes(&self)`: the pair's address beside its length less the
    /// terminator, as the `{ ptr, i64 }` a `&[u8]` is.
    CStrBytes(Place),
    /// A trait object: the value's one word — a reference's address, or the
    /// address a box holds — beside the address of `vtable`. The result is the
    /// two words a [`Ty::Dyn`] local holds.
    MakeDyn { value: Operand, vtable: u32 },
    /// `[a, b, c]`: the elements, in order.
    ArrayLiteral(Vec<Operand>),
    /// `[value; len]`: one value repeated.
    ArrayRepeat { value: Operand, len: u64 },
    /// `base[index]`. The bounds check is codegen's: it knows the base's length
    /// (a constant for an array, the fat pointer's second word for a slice) and
    /// is where the failure block and the panic call are emitted.
    Index { base: Place, index: Operand },
    /// The address of `base[index]`, after the same bounds check a read makes.
    ElementRef { base: Place, index: Operand },
    /// `&arr` as a slice: the array's address and its length.
    MakeSlice { place: Place, elem: ElemTy, len: u64 },
    /// `&arr[start..end]`: a subslice of an array or of another slice.
    SliceRange { base: Place, start: Operand, end: Operand, inclusive: bool },
    /// The data word of a slice operand: the address its first element lives
    /// at, read out of the fat pointer's first word.
    SliceDataPtr(Operand),
    /// The length of an array or a slice, as a `usize`.
    Len(Place),
    /// The length of the vector an element address names, as a `usize`: `v[i].len()`
    /// on a `Vec<Vec<T>>` reads the second word of the element it borrowed, which
    /// is what makes a nested read work without copying the inner header out.
    ElementLen { base: Place, index: Operand },
    /// `&str` from the bytes of a slice: the same two words, read as text.
    MakeStr(Place),
    /// `for c in s.chars()`'s decode step: the Unicode scalar value at byte offset
    /// `at` of the `&str` in `base`, and the offset just past it. The next offset
    /// is what `next` is written with, so one turn of the loop is one decode.
    StrCharStep { base: Place, at: Operand, next: Local },
    /// `String::new()`: three zero words. Nothing is allocated until a byte is
    /// pushed, which is the shape `Vec::new` has.
    StringNew,
    /// `String::from(s)`: a buffer holding the `&str`'s bytes.
    StringFrom(Operand),
    /// `String::with_capacity(n)`: a buffer with room for `n` bytes, no length,
    /// and its capacity exactly `n` — the third word `capacity()` reads.
    StringWithCapacity(Operand),
    /// `s.push_str(t)`: the `&str`'s bytes appended at the length, growing first
    /// when the buffer is full.
    StrPush { base: Place, value: Operand },
    /// `s.push(c)`: the scalar value's UTF-8 encoding appended at the length.
    CharPush { base: Place, value: Operand },
    /// `s.insert(at, c)`: the bytes from `at` moved right by the scalar's width
    /// and the scalar encoded into the hole. The offset must be a character
    /// boundary no further than the length, which is a run-time check.
    StrInsert { base: Place, at: Operand, value: Operand },
    /// `s.remove(at)`: the scalar that starts at `at`, with the bytes after it
    /// moved back over it and the length shortened by its width. The offset must
    /// be a character boundary below the length, which is a run-time check.
    StrRemove { base: Place, at: Operand },
    /// `s.truncate(new_len)`: the length word cut back to `new_len` when it is no
    /// longer than the length, after rustc's `assert!(is_char_boundary(new_len))`.
    /// A length past the end is a no-op, not a panic.
    StrTruncate { base: Place, len: Operand },
    /// `s.replace_range(range, t)`: the range's bytes taken out and the `&str`'s
    /// written where they were. `start`/`end` are the values written, `end` being
    /// the length when the source wrote none; `inclusive` is `a..=b`'s end and the
    /// two `*_written` flags say which ends the source named, which is what
    /// decides whether rustc's `slice::range` checks them and in what order.
    StrReplaceRange { base: Place, start: Operand, end: Operand, start_written: bool, end_written: bool, inclusive: bool, value: Operand },
    /// `s.as_str()` / `s.as_bytes()`: the buffer and its length, as the fat
    /// pointer a `&str` and a `&[u8]` already are.
    StringView(Place),
    /// A string literal: its bytes are `literals[index]` and `len` is the number
    /// of them, so the value is the `&str` fat pointer `(ptr, len)` the type
    /// checker gave it.
    StrLit { index: u32, len: u64 },
    /// A byte literal: its bytes are `literals[index]`, and the value is their
    /// address — the `(ptr, len)` pair when the destination is a `&[u8]`, the
    /// address alone when it is a thin `&[u8; N]`. Nothing is copied: the bytes
    /// are read-only data, so two bodies that hold the same bytes hold one
    /// global.
    BytesLit { index: u32, len: u64 },
    /// A promoted constant: `consts[index]` is its type and its value, and the
    /// value is placed in read-only data rather than built in a slot. It is how a
    /// reference-typed `const` read in a body keeps the address rustc gives it —
    /// `const NAMES: &[&str] = &["a", "b"]` read twice is one read-only array, and
    /// a slot in the frame would be a different address per read and gone at the
    /// end of the statement.
    ConstLit { index: u32 },
    /// `Vec::new()`: no buffer, no length, no capacity.
    VecNew { elem: ElemTy },
    /// `Vec::with_capacity(n)`: a buffer with room for `n` elements, nothing live
    /// in it, and its capacity exactly `n`.
    VecWithCapacity { elem: ElemTy, cap: Operand },
    /// `v.capacity()`: the third word, as a `usize`.
    Capacity(Place),
    /// `v.pop()`: the last live element, and a tag saying whether there was one.
    /// The tag is what the result's `Option<T>` is; the length shrinks by one when
    /// it does.
    Pop(Place),
    /// `v.next()`: the first live element, and the elements after it moved down
    /// one place so the vector holds the rest of a materialised iterator. The tag
    /// is what the result's `Option<T>` is, and the length shrinks by one when it
    /// is set. The vacated last slot is past the new length, so no glue runs over
    /// it — the element it held was moved down by the copy, not copied.
    PopFront(Place),
    /// `v.remove(i)`: the element at `i` moved out into the destination, every
    /// element after it moved down one slot, and the length shrunk by one. The
    /// bound is `i < len` and it is a checked index, exactly as a read's is.
    Remove { base: Place, index: Operand, elem: ElemTy },
    /// `Some(value)`: the tag set, the payload written.
    OptionSome(Operand),
    /// `None`: the tag alone.
    OptionNone { elem: ElemTy },
    /// `o.unwrap_or(default)`: the payload when the tag is set, else the default.
    OptionUnwrapOr { option: Operand, default: Operand },
    /// `o.is_some()` / `o.is_none()`: the tag of an `Option`, or its negation.
    ///
    /// The value is a *place*, not a whole local: a pattern matches the place its
    /// scrutinee names, so the tag read for `match w.p { Pair { n: Some(_) } }` —
    /// with `n` an `Option` — is the tag of the `Option` at `w.p.n`, not of some
    /// local a copy of the struct was read into. A consumer reads the place and,
    /// when its type is a reference, the option the reference points at.
    OptionTag { value: Place, negated: bool },
    /// `o.as_ref()`: the option's tag beside the payload's own address, read out
    /// of the place the option lives in. The result is the `Option<&T>` shape —
    /// a tag and a pointer — and nothing is copied out of the payload, so a
    /// borrowed value's heap block stays its own.
    OptionAsRef(Place),
    /// The payload of an `Option` whose tag is set: the second member of
    /// `{ i1, T }`. A `?` and an `Option`'s `==` both read it, and both have
    /// already branched on the tag when they do. A place, for the reason
    /// [`Rvalue::OptionTag`] carries one.
    OptionPayload(Place),
    /// A float's own method (`to_bits`, `abs`): bits out, or the magnitude.
    FloatMethod { op: busty_typeck::FloatMethod, value: Operand },
    /// `f32::from_bits(u)` / `f64::from_bits(u)`: the float those bits name.
    FloatFromBits { value: Operand, float: busty_store::FloatTy },
    /// `s.replace(from, to)`: the runtime answers the new `String`'s words.
    StrReplace { base: Operand, from: Operand, to: Operand },
    /// `s.to_ascii_lowercase()` / `s.to_ascii_uppercase()`: the runtime answers
    /// the folded text's words, and `upper` picks the direction.
    StrAsciiCase { base: Operand, upper: bool },
    /// `s.repeat(n)`: the runtime answers `n` copies' words. The count's own
    /// multiply is checked in the emitter, where rustc's `capacity overflow`
    /// panic lives.
    StrRepeat { base: Operand, count: Operand },
    /// `s.find(p)`: the byte index of the first occurrence, or none. The runtime
    /// answers `-1` for a miss and the emitter tags the `Option`.
    StrFind { base: Operand, pat: Operand, reverse: bool },
    /// `v.join(sep)` over text elements: the sequence's buffer, how many
    /// elements it holds, the stride between them and the separator. The
    /// runtime reads each element's own bytes, so nothing is copied out of the
    /// sequence and the answer owns one buffer.
    StrJoin { base: Place, sep: Operand, stride: u64 },
    /// `a == b` over two sequences of one element type: the runtime compares the
    /// lengths and then every element by the kind its type names.
    VecEq { left: Place, right: Place, stride: u64, kind: u8 },
    /// `a < b` over two sequences of one element type: the runtime answers the
    /// order as a sign, and `2` for a pair with no order (a `NaN`), which makes
    /// every one of the four operators false.
    VecOrd { left: Place, right: Place, stride: u64, kind: u8, op: BinOp },
    /// `s.trim()`: the text with ASCII whitespace stripped from both ends.
    StrTrim { base: Operand, mode: u8 },
    /// `s.starts_with(p)` (`kind` 0), `ends_with` (1), `contains` (2): a
    /// byte-wise test, answered as a `bool`.
    StrTest { base: Operand, pat: Operand, kind: u8 },
    /// The same three tests where the `P: Pattern` position is a predicate: the
    /// char at the boundary (or each char, for `contains`) is decoded and the
    /// function pointer called with it, which is rustc's `FnMut(char) -> bool`
    /// pattern. `kind` is 0, 1, 2 as above.
    StrTestBy { base: Operand, pred: Operand, kind: u8 },
    /// `c.into_owned()`: the owned half's words, or a copy of the borrowed text.
    CowIntoOwned(Operand),
    /// `s.to_string()` on a `&str`: a copy of the text as a `String`.
    StrToString(Operand),
    /// `BTreeMap::new()`: the runtime's block, keyed and valued at these widths,
    /// with `cmp` the comparator a key of this crate's own type orders through.
    BTreeNew { key: Ty, value: Ty, cmp: Option<DefId> },
    /// `m.insert(k, v)`: the replaced value, or `None` when the key was new.
    BTreeInsert { map: Place, key: Operand, value: Operand },
    /// `m.get(k)` / `m.get_mut(k)`: an `Option` over the stored value's address.
    BTreeGet { map: Place, key: Operand, mutable: bool },
    /// `m.contains_key(k)`.
    BTreeContains { map: Place, key: Operand },
    /// `m.remove(k)`: the removed value, or `None`.
    BTreeRemove { map: Place, key: Operand },
    /// `m.len()`.
    BTreeLen(Place),
    /// `m.entry(k)`: the block and the key, held until `or_insert` writes in
    /// sorted position.
    BTreeEntryNew { map: Place, key: Operand },
    /// `map.keys()` and its six siblings: the walk's three words — the table's
    /// block, the front cursor at zero and the back cursor at the length. Built
    /// here rather than as three field stores because the block is a `ptr` and the
    /// value it comes from is the map's own aggregate: a store of one into a slot
    /// of the other is a type mismatch to an assembler, which is the whole of what
    /// the second backend said about it.
    BTreeWalkNew { map: Place },
    /// `e.or_insert(v)`: the stored value's address.
    BTreeOrInsert { entry: Operand, value: Operand },
    /// Whether the entry's key is already in its table.
    BTreeEntryPresent { entry: Operand },
    /// `o.into_mut()`: the stored value's address after the entry's probe key
    /// has been given back.
    BTreeEntryIntoMut { entry: Operand },
    /// `o.get()` / `o.get_mut()`: the stored value's address, entry left alive.
    BTreeEntryValue { entry: Operand, mutable: bool },
    /// `o.insert(v)`: `v` written into the occupied slot, and the old value.
    BTreeEntryInsert { entry: Operand, value: Operand },
    /// `o.remove()`: the value taken out of the occupied slot, the entry
    /// consumed and the slot released.
    BTreeEntryRemove { entry: Operand },
    /// `o.remove_entry()`: the key the table kept and the value from its slot,
    /// both taken out with the entry consumed.
    BTreeEntryRemoveEntry { entry: Operand },
    /// `m.iter()`'s running index: the `i`th entry in key order.
    BTreeNext { map: Operand, index: Local },
    /// `s.insert(v)`: 1 when the value was already in the table, which is the
    /// complement of what `BTreeInsert` answers.
    BTreeSetInsert { set: Place, elem: Operand },
    /// `s.contains(&v)`.
    BTreeSetContains { set: Place, elem: Operand },
    /// `s.remove(&v)`: 1 when the value was there.
    BTreeSetRemove { set: Place, elem: Operand },
    /// `s.clear()`: the table keeps its buffer and forgets its length.
    BTreeClear(Place),
    /// `map.append(&mut other)`: the source's sorted columns merged into the
    /// destination and the source left empty.
    BTreeAppend { map: Place, other: Place },
    /// `list.pop_front()` / `list.pop_back()`: the runtime takes the node off the
    /// end the flag names and writes the value into a slot, and the answer is the
    /// `Option<T>` that slot and the call's status build.
    ListPop { list: Place, elem: Ty, from_front: bool },
    /// `list.clear()`: a pop per node, each element released out of the slot it
    /// landed in. It is the caller's body and not a runtime call because the
    /// element's destructor is code only this module can emit.
    ListClear { list: Place, elem: Ty },
    /// One turn of `for item in &list`: the node the cursor names becomes the
    /// loop's reference, and the cursor is moved to the next node — the node
    /// address itself, as a `usize` local, `0` at the end. The walk reads a
    /// linked chain, so the cursor is a node and not an index: an index would
    /// be the same chain walked from the head on every turn.
    ListStep { cursor: Local },
    /// A `Cow` view (`as_ref`): the borrowed text, or the owned text's view.
    CowView(Operand),
    /// `std::panic::catch_unwind(f)`: the checkpoint form. `f` is built, then
    /// armed; the block `caught` runs when the unwind longjmps back and
    /// answers `Err`; `done` answers `Ok` with `value`.
    CatchUnwind { callee: Operand, value: Local },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Callee {
    /// A `println!`, lowered to a call to libc's `printf` with the format this
    /// body's string table holds at the index.
    Println(u32),
    /// A panic: rustc's frame naming the statement's place, then libc's `fputs`
    /// of the message this body's string table holds at the index, then the
    /// backtrace note — all to stderr, and then `busty_unwind`, which runs the
    /// `Drop` glue of every live local in every frame above this one and ends the
    /// process with rustc's panic status. The message is written before the glue
    /// runs, so the output order is rustc's. Nothing here returns, so the block
    /// that holds the call ends there.
    Panic(u32),
    /// The frame a panic writes before its message: `thread 'main' (<pid>)
    /// panicked at <file>:<line>:<col>:`. Its own statement because a message
    /// this build formats into a sink is written when the sink flushes, and the
    /// frame has to be out before any of it — the place is the statement's own
    /// panic site.
    PanicFrame,
    /// The line rustc writes after a panic's message.
    PanicNote,
    /// An ordinary call to another item of this crate.
    Func(DefId),
    /// A call through a function pointer the operand holds.
    Ptr(Operand),
    /// A call through a closure value: the operand is the pair of words, and the
    /// closure's row names the signature and the shim the call reaches.
    Closure(Operand),
    /// A call dispatched through a trait object: the first argument is the
    /// receiver's two words, its second word is the vtable, and `slot` is the
    /// entry to load. Nothing here names the concrete type — that is the whole
    /// point of the object. `sig` indexes the crate's `fn_ptrs` table, because a
    /// table holds addresses and the type each one is called at is not written in
    /// one.
    Vtable { slot: u32, sig: u32 },
    /// A method a **declared bound** promises, dispatched at the type `self_ty`:
    /// `fn f<T: A>(x: T)` calling `x.m()` names no body at all, because `T` is a
    /// parameter and `A::m` is a row in the trait's declaration. `slot` is that
    /// row's position in `TraitDef.methods`, and `self_ty` is the receiver's own
    /// type — a `Ty::Param` in a template body, which the instantiation the body
    /// is compiled at substitutes, so the callee that runs is that type's impl.
    ///
    /// A template body is lowered and never emitted — every object comes from a
    /// body re-checked at an argument — so this reaches the backend only through
    /// [`crate::carry`]'s reader, which has already answered it with a
    /// [`Callee::Func`]. The encoder refuses a body holding one, and the backend
    /// names the shape rather than emitting a call to a symbol nobody defines.
    Bound { trait_def: DefId, slot: u32, self_ty: Ty },
    /// A prelude routine the backend lowers to a kernel call, or one of the
    /// compiler-lowered `core::fmt` leaves: [`Intrinsic`] names which. The
    /// arguments are the call's own, the receiver first; what the operation
    /// returns is the backend's, and a fallible one returns `-1` (or a status)
    /// that this layer wraps in a `Result`. The helper a `core::fmt` leaf becomes
    /// is emitted beside the module, so its signature is not a declared one and
    /// the callee has no `DefId`.
    Intrinsic(Intrinsic),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Operand {
    Copy(Local),
    Int(i128, Ty),
    Float(f64, Ty),
    Bool(bool),
    /// The unit value: only ever a call's discarded result.
    Unit,
    /// The address of a function item, `@symbol` at emission time.
    FnAddr(DefId),
    /// A string literal, by its index in the body's literal table. It is a
    /// pointer and a length, so the backend renders it as a constant pair rather
    /// than as one machine value.
    Str(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct Local(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum UnwindAction {
    /// A call with no cleanup of its own: libc's `printf` does not unwind, and a
    /// call to another item of this crate needs none. That a panic anywhere unwinds
    /// is not this field's business — the records a frame pushes are what a panic
    /// walks, and the panic itself is a terminator's own block.
    #[default]
    Unreachable,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Terminator {
    Return(Option<Operand>),
    Goto(Bb),
    /// A two-way branch: `if`/`while` lower to a comparison into a temporary and
    /// this.
    Switch { cond: Operand, then_bb: Bb, else_bb: Bb },
    /// A block no path reaches, or the terminator a block left open gets.
    Unreachable,
}

/// Every operand an rvalue carries, whichever shape it has. A function address is
/// handled in any of them — `let f = AtomicUsize::new; f(1)` names a body through
/// an operand of a `Use`, which is as much a reference as a call's argument — so
/// this is the set `callees` reads rather than the two shapes it used to name.
pub fn operands_of(rvalue: &Rvalue) -> Vec<&Operand> {
    match rvalue {
        Rvalue::AssocConst { .. } | Rvalue::AssocFn { .. } => Vec::new(),
        Rvalue::Use(operand) => vec![operand],
        Rvalue::Unary(_, operand) => vec![operand],
        Rvalue::Binary(_, left, right) => vec![left, right],
        Rvalue::Call { args, .. } => args.iter().collect(),
        Rvalue::Aggregate { fields, .. } => fields.iter().collect(),
        Rvalue::ClosureFnPtr(operand)
        | Rvalue::Heap(operand)
        | Rvalue::Deref(operand)
        | Rvalue::BoxSliceFrom(operand)
        | Rvalue::BoxUnsize { value: operand, .. }
        | Rvalue::VecFromSlice(operand)
        | Rvalue::BorrowedElems(operand) => {
            vec![operand]
        }
        Rvalue::CStrBox(_) | Rvalue::StrBox(_) | Rvalue::VecBox(_) | Rvalue::StrIntoBytes(_) | Rvalue::CStrRef(_) | Rvalue::CStrBytes(_) => Vec::new(),
        Rvalue::MakeDyn { value, .. } => vec![value],
        Rvalue::Cast { value, .. } => vec![value],
        Rvalue::ElementGet { index, .. } => vec![index],
        Rvalue::Remove { index, .. } => vec![index],
        Rvalue::UnwrapOr { value, default } => vec![value, default],
        Rvalue::IntMethod { value, arg, arg2, .. } => match (arg, arg2) {
            (Some(arg), Some(arg2)) => vec![value, arg, arg2],
            (Some(arg), None) | (None, Some(arg)) => vec![value, arg],
            (None, None) => vec![value],
        },
        Rvalue::PtrOffset { value, count } => vec![value, count],
        Rvalue::PtrCopy { src, dst, count, .. } => vec![src, dst, count],
        Rvalue::PtrWriteBytes { dst, value, count } => vec![dst, value, count],
        Rvalue::ElemEq { left, right, .. } => vec![left, right],
        Rvalue::ArrayLiteral(items) => items.iter().collect(),
        Rvalue::ArrayRepeat { value, .. } => vec![value],
        Rvalue::Index { index, .. } | Rvalue::ElementRef { index, .. } => vec![index],
        Rvalue::SliceRange { start, end, .. } => vec![start, end],
        Rvalue::SliceDataPtr(operand) => vec![operand],
        Rvalue::VecWithCapacity { cap, .. } => vec![cap],
        Rvalue::OptionTag { .. } | Rvalue::OptionAsRef(_) | Rvalue::OptionPayload(_) => Vec::new(),
        Rvalue::OptionSome(operand) => vec![operand],
        Rvalue::StringFrom(operand) => vec![operand],
        Rvalue::StringWithCapacity(operand) => vec![operand],
        Rvalue::StrPush { value, .. } | Rvalue::CharPush { value, .. } => vec![value],
        Rvalue::StrInsert { at, value, .. } => vec![at, value],
        Rvalue::StrRemove { at, .. } => vec![at],
        Rvalue::StrTruncate { len, .. } => vec![len],
        Rvalue::StrReplaceRange { start, end, value, .. } => vec![start, end, value],
        Rvalue::OptionUnwrapOr { option, default } => vec![option, default],
        Rvalue::FloatMethod { value, .. } | Rvalue::FloatFromBits { value, .. } => vec![value],
        Rvalue::StrReplace { base, from, to } => vec![base, from, to],
        Rvalue::StrAsciiCase { base, .. } => vec![base],
        Rvalue::StrRepeat { base, count } => vec![base, count],
        Rvalue::StrFind { base, pat, .. } => vec![base, pat],
        Rvalue::StrJoin { sep, .. } => vec![sep],
        Rvalue::VecEq { .. } | Rvalue::VecOrd { .. } => Vec::new(),
        Rvalue::StrToString(operand) | Rvalue::CowView(operand) | Rvalue::StrTrim { base: operand, .. } | Rvalue::CowIntoOwned(operand) => vec![operand],
                    Rvalue::StrTest { base, pat, .. } => vec![base, pat],
                    Rvalue::StrTestBy { base, pred, .. } => vec![base, pred],
        Rvalue::BTreeNew { .. } | Rvalue::BTreeLen(_) => Vec::new(),
        Rvalue::BTreeInsert { key, value, .. } => vec![key, value],
        Rvalue::BTreeGet { key, .. } | Rvalue::BTreeContains { key, .. } | Rvalue::BTreeRemove { key, .. } => vec![key],
        Rvalue::BTreeEntryNew { key, .. } => vec![key],
        Rvalue::BTreeWalkNew { .. } => Vec::new(),
        Rvalue::BTreeSetInsert { elem, .. }
        | Rvalue::BTreeSetContains { elem, .. }
        | Rvalue::BTreeSetRemove { elem, .. } => vec![elem],
        Rvalue::BTreeClear(_) | Rvalue::BTreeAppend { .. } => Vec::new(),
        Rvalue::BTreeOrInsert { entry, value } => vec![entry, value],
        Rvalue::BTreeEntryPresent { entry } | Rvalue::BTreeEntryIntoMut { entry } | Rvalue::BTreeEntryValue { entry, .. } => vec![entry],
        Rvalue::BTreeEntryInsert { entry, value } => vec![entry, value],
        Rvalue::BTreeEntryRemove { entry } | Rvalue::BTreeEntryRemoveEntry { entry } => vec![entry],
        Rvalue::BTreeNext { map, .. } => vec![map],
        Rvalue::ListStep { .. } | Rvalue::ListPop { .. } | Rvalue::ListClear { .. } => Vec::new(),
        Rvalue::CatchUnwind { callee, .. } => vec![callee],
        Rvalue::Read(_)
        | Rvalue::Borrow(_)
        | Rvalue::Closure { .. }
        | Rvalue::Discriminant(_)
        | Rvalue::MakeSlice { .. }
        | Rvalue::Len(_)
        | Rvalue::ElementLen { .. }
        | Rvalue::StrLit { .. }
        | Rvalue::BytesLit { .. }
        | Rvalue::ConstLit { .. }
        | Rvalue::StrCharStep { .. }
        | Rvalue::StringNew
        | Rvalue::StringView(_)
        | Rvalue::MakeStr(_)
        | Rvalue::OptionNone { .. }
        | Rvalue::VecNew { .. }
        | Rvalue::Capacity(_)
        | Rvalue::Pop(_)
        | Rvalue::PopFront(_) => Vec::new(),
    }
}

/// Every function this body calls or takes the address of, so a caller can be
/// compiled before a callee that only it names. A generic definition is not here:
/// its bodies exist per instantiation, and the instantiations are the checker's
/// list, not this one.
/// The vtable rows this body builds, in the order it builds them and without
/// repeats: the same walk the backend's declaration pass makes, so the two agree
/// on which tables the module names.
pub fn vtables(mir: &MirBody) -> Vec<u32> {
    let mut rows = Vec::new();
    for block in &mir.blocks {
        for statement in &block.statements {
            if let Statement::Assign(_, Rvalue::MakeDyn { vtable, .. }) = statement {
                if !rows.contains(vtable) {
                    rows.push(*vtable);
                }
            }
        }
    }
    rows
}

pub fn callees(mir: &MirBody) -> Vec<DefId> {
    let mut out: Vec<DefId> = Vec::new();
    let mut push = |def: DefId| {
        if !out.contains(&def) {
            out.push(def);
        }
    };
    for block in &mir.blocks {
        for statement in &block.statements {
            let operands: Vec<&Operand> = match statement {
                Statement::Assign(_, rvalue) => match rvalue {
                    Rvalue::Call { callee, args } => {
                        if let Callee::Func(def) = callee {
                            push(*def);
                        }
                        operands_of(rvalue).into_iter().chain(args.iter()).collect()
                    }
                    _ => operands_of(rvalue),
                },
                Statement::Store { value, .. } | Statement::StoreIndex { value, .. } => vec![value],
                Statement::Push { value, .. } => vec![value],
                Statement::Reserve { additional, .. } => vec![additional],
                Statement::Swap { i, j, .. } => vec![i, j],
                Statement::Insert { index, value, .. } => vec![index, value],
                // A `Copy` of the cursor is not in the statement's operand list —
                // it is a local the release reads — so only the count is here.
                Statement::Truncate { len, .. } => vec![len],
                Statement::Dedup { .. } => Vec::new(),
                Statement::ElementMove { from, to, .. } => vec![from, to],
                Statement::ElementDrop { index, .. } => vec![index],
                Statement::SetVecLen { value, .. } => vec![value],
                Statement::VecDrain { .. } => Vec::new(),
                Statement::VecExtend { .. } | Statement::VecSort { .. } => Vec::new(),
                Statement::Clear { .. }
                | Statement::DropVec { .. }
                | Statement::DropArray { .. }
                | Statement::ReleaseVec { .. }
                | Statement::MoveVec { .. }
                // A drop or a box free names a place, and the glue it runs is a
                // symbol codegen derives, not a callee this list carries.
                | Statement::Drop(_)
                | Statement::Inert(_)
                | Statement::FreeBox(_) => Vec::new(),
            };
            for operand in operands {
                if let Operand::FnAddr(def) = operand {
                    push(*def);
                }
            }
        }
        if let Some(Terminator::Return(Some(Operand::FnAddr(def)))) = &block.terminator {
            push(*def);
        }
    }
    out
}

impl MirBody {
    /// The labels the backend prints for the body's blocks.
    pub fn block_count(&self) -> u32 {
        self.blocks.len() as u32
    }
}

impl Footprint for MirBody {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.blocks)
            + self.blocks.iter().map(|b| busty_span::vec_capacity_bytes(&b.statements)).sum::<u64>()
            + self.literals.iter().map(|l| l.bytes.len() as u64).sum::<u64>()
            + busty_span::vec_capacity_bytes(&self.locals)
            + busty_span::vec_capacity_bytes(&self.unwind)
            + busty_span::vec_capacity_bytes(&self.panics)
    }
}

/// Build one body's MIR from its checked tree. Returns `None` with a coded
/// diagnostic when the body's own invariants do not hold — never a silently
/// half-built body.
pub fn build(store: &Store, res: &Resolution, checked: &CheckedBody, body: BodyId, diags: &mut Diags) -> Option<MirBody> {
    if body != checked.body {
        diags.error(
            busty_diag::Code::NOT_BUILT,
            busty_span::Span::DUMMY,
            format!("MIR asked for body {body} but the check produced body {}", checked.body),
        );
        return None;
    }
    let mut builder = Builder {
        store,
        res,
        mir: MirBody {
            owner: checked.owner,
            ret: checked.sig.ret,
            locals: checked.locals.iter().map(|local| local.ty).collect(),
            globals: checked.statics.iter().map(|(local, row)| (Local(*local), *row)).collect(),
            params: checked.params.len() as u32,
            blocks: vec![BasicBlock::default()],
            literals: Vec::new(),
            consts: Vec::new(),
            unwind: Vec::new(),
            panics: Vec::new(),
        },
        current: 0,
        open: true,
        at: None,
        loops: Vec::new(),
        scopes: vec![Scope { locals: checked.params.iter().map(|local| Local(*local)).collect() }],
        extended_into: None,
        flags: vec![None; checked.locals.len()],
        temp_releases: Vec::new(),
        release_cursors: Vec::new(),
            drops: checked
            .locals
            .iter()
            .enumerate()
            .filter(|(_, local)| !local.moved && matches!(local.ty, Ty::Vec { .. } | Ty::String))
            .map(|(index, _)| VecRelease { local: Local(index as u32), from: None })
            .collect(),
        temps: Vec::new(),
        statement_ids: Vec::new(),
        next_statement_id: 0,
        statement_temps: Vec::new(),
        moved_fields: Vec::new(),
    };
    for index in 0..checked.params.len() {
        let local = Local(checked.params[index]);
        if let Some(ty) = builder.mir.locals.get(local.0 as usize).copied() {
            // The same question a `let` asks of what it binds: a parameter that
            // owns a buffer is released at the end of the body like any binding, and
            // a release a panicking destructor interrupted has to be resumable — so
            // it carries a flag that says it still holds its buffer, set here rather
            // than left as the record's own "not yet built" false.
            if releases_on_drop(store, ty) {
                builder.set_flag(local, true);
            }
        }
    }
    let value = match builder.lower_scoped_block(&checked.block, None, false) {
        Ok(value) => value,
        // A body that lowers only part way is not a shorter body: the statements
        // after the one that failed would never run, and a binary built from the
        // part that did would print less and exit 0. The failure is this
        // compiler's own and says so, naming the item and the expression.
        Err(()) => {
            let at = builder.at.unwrap_or(busty_span::Span::DUMMY);
            diags.error(
                busty_diag::Code::NOT_BUILT,
                at,
                format!(
                    "the body of def {} cannot be lowered past this expression, which has no MIR: \
                     emitting the statements lowered so far would compile a shorter function than the source",
                    checked.owner
                ),
            );
            return None;
        }
    };
    if builder.open {
        // The end of the body: the temporaries its tail expression built, then
        // its locals and then its parameters, in one reverse-declaration walk.
        builder.exit_temps();
        builder.drop_down_to(0);
        // A body whose type is `!` never returns: `fn f() -> i32 { loop {} }`
        // ends in an unreachable terminator rather than returning a value it does
        // not have.
        match checked.ty {
            Ty::Never => builder.terminate(Terminator::Unreachable),
            // A body of type `()` returns nothing: its last expression's value is
            // the unit value, and a `return` of that is not a returned value.
            Ty::Unit => builder.terminate(Terminator::Return(None)),
            _ => builder.terminate(Terminator::Return(value)),
        }
    }
    // Read out of the builder before its MIR moves: the panic plan is built from
    // words the body has already written down, not from anything left to lower.
    let moved_fields = builder.moved_fields.clone();
    let flags = builder.flags.clone();
    let temp_releases = builder.temp_releases.clone();
    let release_cursors = builder.release_cursors.clone();
    let mut mir = builder.mir;
    // A moved-field flag says "this path took the field out", so it starts false
    // wherever the parent starts holding a value. A binding is assigned one, and a
    // parameter never is — its value arrives with the frame, so the entry block is
    // where its flag starts. Both are the parent's *initialisation*: the flag its
    // own drop reads is set on other occasions too (a temporary's, after the field
    // has already left it), and those are not a fresh value.
    if !moved_fields.is_empty() {
        let params = mir.params as u32;
        let entry: Vec<Statement> = moved_fields
            .iter()
            .filter(|(parent, _, _)| parent.0 < params)
            .map(|(_, _, flag)| Statement::Assign(*flag, Rvalue::Use(Operand::Bool(false))))
            .collect();
        let spliced = entry.len() as u32;
        for (offset, statement) in entry.into_iter().enumerate() {
            mir.blocks[0].statements.insert(offset, statement);
        }
        if spliced > 0 {
            for site in mir.panics.iter_mut().filter(|site| site.block == 0) {
                site.stmt += spliced;
            }
        }
        for index in 0..mir.blocks.len() {
            let original = std::mem::take(&mut mir.blocks[index].statements);
            let mut rebuilt = Vec::with_capacity(original.len() + 1);
            // Where each statement the block had now sits, so a panic site keeps
            // naming the statement that can panic rather than the one the reset
            // pushed in front of it.
            let mut moved_to = Vec::with_capacity(original.len());
            for statement in original {
                moved_to.push(rebuilt.len());
                let written = match &statement {
                    Statement::Assign(local, _) => Some(*local),
                    _ => None,
                };
                rebuilt.push(statement);
                let Some(written) = written else { continue };
                for (parent, _, flag) in &moved_fields {
                    if written == *parent {
                        rebuilt.push(Statement::Assign(*flag, Rvalue::Use(Operand::Bool(false))));
                    }
                }
            }
            mir.blocks[index].statements = rebuilt;
            for site in mir.panics.iter_mut().filter(|site| site.block as usize == index) {
                if let Some(at) = moved_to.get(site.stmt as usize) {
                    site.stmt = *at as u32;
                }
            }
        }
    }
    // A release cursor starts at "nothing has left this vector" on every path,
    // not only on the paths that reach the release: a panic before the release's
    // own store runs walks the frame, and a cursor read from whatever the frame
    // held would free the elements from an index nobody chose. Zero is the whole
    // vector, which is the answer for a walk that never took an element — and the
    // cursor is a temporary of this body, so the entry block is where every path
    // through it starts.
    let usize_ty = Ty::Int(IntTy::Usize);
    for (offset, (_, cursor)) in release_cursors.iter().enumerate() {
        mir.blocks[0].statements.insert(
            offset,
            Statement::Assign(*cursor, Rvalue::Use(Operand::Int(0, usize_ty))),
        );
    }
    // A panic site is a statement's *index*, so the stores just spliced in front of
    // the entry block move every site that block holds. The rows are the reader's
    // `file:line:col`, and one left pointing at its old index names the statement
    // that now sits there instead — or nothing at all.
    if !release_cursors.is_empty() {
        let spliced = release_cursors.len() as u32;
        for site in &mut mir.panics {
            if site.block == 0 {
                site.stmt += spliced;
            }
        }
    }
    // A `main` returning `Result<(), E>` hands that value to the report that ends
    // the program — rustc's `Termination` — so every path out of the body leaves
    // through it, the explicit `return`s and the `?`s as well as the end. The
    // rewrite happens on the built body rather than in the checker because a
    // `return` and a `?` are terminators here and expressions there.
    if let Some(report) = checked.report {
        let dest = Local(mir.locals.len() as u32);
        mir.locals.push(Ty::Unit);
        for block in &mut mir.blocks {
            match block.terminator.take() {
                Some(Terminator::Return(Some(value))) => {
                    block.statements.push(Statement::Assign(
                        dest,
                        Rvalue::Call { callee: Callee::Func(report), args: vec![value] },
                    ));
                    block.terminator = Some(Terminator::Return(None));
                }
                other => block.terminator = other,
            }
        }
    }
    // The cursor a vector binding's release advances, when it has one: a release
    // that a panicking destructor interrupted left it past the element whose glue
    // ran, which is what keeps the unwind walk from giving the same elements back.
    let cursor_of = |local: Local| {
        release_cursors.iter().find(|(vector, _)| *vector == local).map(|(_, cursor)| *cursor)
    };
    // What a panic unwinding through this frame releases: every binding that owns
    // something, newest first, with the flag that says it still holds it. A
    // temporary that a statement registered is here too — it has a flag, so a
    // panic raised while it is still live releases it exactly once, and one that
    // was never built or already released is skipped.
    mir.unwind = (0..mir.locals.len())
        .rev()
        .filter_map(|index| {
            let local = Local(index as u32);
            let cursor = match mir.locals[index] {
                Ty::Vec { .. } => cursor_of(local),
                _ => None,
            };
            match flags.get(index).copied().flatten() {
                Some(flag) => Some(UnwindEntry { local, flag: Some(flag), from: cursor }),
                // A vector's release needs no flag, but it does need the move
                // record: a binding that gave its buffer away holds a copy of words
                // that are somebody else's, and freeing them is a double free. A
                // temporary has no move record, so only a flagged one is here.
                None if matches!(mir.locals[index], Ty::Vec { .. })
                    && checked.locals.get(index).is_some_and(|binding| !binding.moved) =>
                {
                    Some(UnwindEntry { local, flag: None, from: cursor })
                }
                None => None,
            }
        })
        // The vectors this body holds in a temporary of its own, in the order they
        // were first held: a by-value `for`'s copy of the vector, the two halves of
        // a concatenation. A temporary carries no flag, and it needs none — every
        // release zeroes the words it gave back, so a temporary the statement before
        // the panic already released answers with an empty buffer here rather than
        // freeing it twice.
        .chain(temp_releases.iter().map(|release| UnwindEntry {
            local: release.local,
            flag: None,
            from: release.from,
        }))
        .collect();
    for (index, block) in mir.blocks.iter_mut().enumerate() {
        if block.terminator.is_none() {
            diags.error(
                busty_diag::Code::NOT_BUILT,
                busty_span::Span::DUMMY,
                format!("MIR block {index} of def {} has no terminator", mir.owner),
            );
            return None;
        }
    }
    if mir.blocks.is_empty() {
        diags.error(
            busty_diag::Code::NOT_BUILT,
            busty_span::Span::DUMMY,
            format!("MIR for def {} has no blocks", mir.owner),
        );
        return None;
    }
    // A sequence an iterator adaptor named (`Ty::ChainSeq`) is the vector a chain
    // materialises: it draws the same three words and every encoder, place walk and
    // release below reads a vector. The checker keeps the name only for the one rule
    // that has to tell a collection demand from an adapter one, so the body is read
    // out here as the vector it is — one normalisation where codegen can see it,
    // rather than a `Ty::Vec` arm beside every match that means "a vector".
    for local in &mut mir.locals {
        if let Ty::ChainSeq { elem } = *local {
            *local = Ty::Vec { elem };
        }
    }
    Some(mir)
}

/// Where a `break` and a `continue` go, for each enclosing loop.
struct LoopTarget {
    /// The name `'a:` wrote, if the loop has one: a `break 'a` reaches the nearest
    /// target carrying it, which is how a nested loop exits the one it names
    /// rather than the innermost.
    label: Option<String>,
    head: Bb,
    exit: Bb,
    /// The scope depth at the loop's own block: what a `break` or `continue`
    /// leaves behind is every scope opened inside it.
    depth: usize,
}

/// Whether a value of this type owns something a drop has to release. Codegen
/// decides the same question exactly, from the layouts; this is the coarse test
/// that puts a `Drop` where one might be needed.
/// Whether a value of `ty` owns anything a drop releases. The tuple table is the
/// store's because a tuple has no def to look its elements up by.
impl<'a> Builder<'a> {
    /// The element a type is, interning a container's row through the store this
    /// body was built with.
    fn elem_of(&self, ty: Ty) -> Option<ElemTy> {
        match ty {
            Ty::Vec { .. } => self.store.pointee_row(ty).map(ElemTy::Vec),
            other => ElemTy::inline_of(other),
        }
    }
}

/// Whether `ty` is a trait object's two words as a *value*: the pair `&dyn T`
/// and `*const dyn T` both are. A place of the object type itself
/// (`Ty::DynPointee`) is not one — it has no size — and an owning object is a
/// box, not a pair a dereference of it is.
fn is_object_pair(ty: Ty) -> bool {
    match ty {
        Ty::Dyn { row, .. } if !row.owned() => true,
        Ty::RawPtr { elem: busty_store::ElemTy::Dyn { owned: false, .. }, .. } => true,
        _ => false,
    }
}

/// Whether the value an expression reads is *someone else's* storage: a field of
/// a pointee, reached through a reference the expression does not hold in a place
/// of its own.
///
/// The copy such a read makes is a read-only view of the pointee's words, so it is
/// never registered for release — a `Vec` field read this way printed `[]` on the
/// second print and then aborted in `free`, because the first print released a
/// buffer the group still owned.
fn reads_through_a_reference(expr: &TExpr) -> bool {
    match &expr.kind {
        TExprKind::ReadField { base, deref: true, .. } => {
            matches!(base.ty, Ty::Ref { .. } | Ty::RefTo { .. } | Ty::PrimRef { .. })
        }
        _ => false,
    }
}

fn owns_something(store: &Store, ty: Ty) -> bool {
    match ty {
        Ty::Box(_) | Ty::BoxUnsized(_) | Ty::BoxSlice { .. } | Ty::BoxStr | Ty::Adt(_) | Ty::Array { .. } => true,
        Ty::Dyn { row, .. } if row.owned() => true,
        // An `Option` owns what its payload owns: `Some(rc)` releases the handle
        // when the value goes, `None` releases nothing — the tag's business at
        // the drop site.
        Ty::Option { .. } => option_owns(store, ty),
        // A tuple owns whatever its elements own: `(String, u8)` releases its
        // first field at the end of the scope that holds it, in order. A vector is
        // a buffer the allocator owns rather than glue — the same question an
        // `Option` payload asks — so it is asked here as well.
        Ty::Tuple(index) => store.tuple_of(index).is_some_and(|elements| {
            elements.iter().any(|element| {
                releases_on_drop(store, *element)
            })
        }),
        _ => false,
    }
}

/// Whether a value of this type releases anything when it goes: its own glue (a
/// `Drop` impl, a box's block, an owning field), the buffer a `String` or a `Vec`
/// holds, or a payload of either behind an `Option` tag — which `owns_something`
/// already asks through its `Option` arm, so `option_owns` is not a third question
/// here and the sites that used to spell all three out are asking this one.
fn releases_on_drop(store: &Store, ty: Ty) -> bool {
    owns_something(store, ty) || owns_buffer(ty) || matches!(ty, Ty::Param(_) | Ty::Assoc(_))
}

/// Whether a type owns a buffer the runtime frees rather than one its own glue
/// releases. A `String` and a `Vec` are freed by `Statement::DropVec`, and a
/// `Statement::Drop` of one frees nothing, which is why the two questions are
/// asked apart: `owns_something` answers "does its glue have work to do" and
/// this answers "does a buffer have to go back to the allocator".
fn owns_buffer(ty: Ty) -> bool {
    matches!(ty, Ty::String | Ty::Vec { .. })
}

/// The place one projection deeper than `place`: the empty-slot walk's way into a
/// composite it is emptying.
fn projected(place: &Place, projection: Projection) -> Place {
    let mut projections = place.projections.clone();
    projections.push(projection);
    Place { local: place.local, projections }
}

/// Whether an `Option` owns its payload's value: `Some(x)` releases `x`, `None`
/// releases nothing, which is the tag's business at the drop site.
fn option_owns(store: &Store, ty: Ty) -> bool {
    match ty {
        Ty::Option { elem } => {
            // A boxed payload carries its type in its row rather than inline, and
            // it owns the block: `Some(b)` releases it where `None` releases
            // nothing, which is the tag's business at the drop site below. Every
            // other element is its own type inline, so this arm is the only one
            // where the two questions differ.
            let payload = match elem {
                ElemTy::Box(_) => elem.ty(store),
                other => other.inline_ty().unwrap_or(Ty::Unit),
            };
            owns_something(store, payload) || owns_buffer(payload)
        }
        _ => false,
    }
}

/// The place a `Some` payload lives in, given the place the option was read from.
/// The option is a tag beside its payload, so member one is the payload, one step
/// past whatever reference the scrutinee came through. A borrow of this place is
/// the payload's address, which is what a binding by reference stores.
fn option_payload_place(place: &Place) -> Place {
    let mut projections = place.projections.clone();
    projections.push(Projection::Field(1));
    Place { local: place.local, projections }
}

/// Whether a pattern's own leading shape names a reference: a written `&`, or an
/// `@` name in front of one. Such a pattern reads its layer of the scrutinee
/// itself, one dereference from the type the scrutinee has, so the binding mode's
/// read-through does not apply to it — rustc peels by default-binding-mode only
/// for a pattern that cannot match the reference as written, which is what
/// `match r { &&v => … }` over a `&&usize` is not.
fn leads_with_reference(pattern: &TPat) -> bool {
    match pattern {
        TPat::RefDeref { .. } => true,
        TPat::At { inner, .. } => leads_with_reference(inner),
        TPat::Or(alternatives) => alternatives.iter().all(leads_with_reference),
        _ => false,
    }
}

/// The dereferences a scrutinee is read through before `pattern` sees it: a
/// reference pattern reads none of them itself — it names the first layer — and
/// every other pattern is matched in the type the binding mode peels to.
fn scrutinee_derefs(store: &Store, ty: Ty, pattern: &TPat) -> Vec<Projection> {
    match leads_with_reference(pattern) {
        true => return Vec::new(),
        false => binding_mode_derefs(store, ty),
    }
}

/// The dereferences a reference scrutinee is read through before the patterns see
/// it: rustc's default binding mode peels every reference layer, so a pattern over
/// `&&Option<T>` matches the option itself and a payload borrowed out of it is the
/// payload's own address rather than the address of a pointer to it.
fn binding_mode_derefs(store: &Store, ty: Ty) -> Vec<Projection> {
    // The layer map is the checker's own — one walk in `busty-store`, so the
    // projection the patterns are matched in is the type the checker typed them
    // against and the backend's reads are at the same depth.
    store.pattern_layers(ty).iter().map(|_| Projection::Deref).collect()
}

/// Whether a pattern takes the matched value over: some binding of it by value
/// that owns something, of the whole scrutinee (`x => …`) or of one of its fields
/// (`E::A(n) => …`). A `_`, a tag-only variant arm (`E::B => …`) and a literal
/// read only, and so does every binding written `ref` — it holds the field's
/// address, so the field keeps its owner and that owner still frees it — and a
/// binding of a scalar owns nothing to release either way.
///
/// This is what decides who releases the scrutinee: the pattern that takes the
/// value over hands it to its bindings, and one that does not leaves it in the
/// place it was read from. `Some(_)` is not a read when its payload owns
/// something — the payload is bound either way, and only the shape of the pattern
/// may be a wildcard, not the binding that carries it — which the type alone
/// cannot tell, so an `Option` pattern counts as taking the value over.
fn pattern_moves_owned(store: &Store, locals: &[Ty], pattern: &TPat) -> bool {
    let owns = |local: &u32| {
        let ty = locals.get(*local as usize).copied().unwrap_or(Ty::Unit);
        releases_on_drop(store, ty)
    };
    match pattern {
        TPat::Bind(local) => owns(local),
        TPat::OptionSome { local, by_ref, binds } => *binds && !*by_ref && owns(local),
        TPat::Variant { bindings, .. } => bindings.iter().any(|(_, local, by_ref)| !*by_ref && owns(local)),
        TPat::Slice { bindings, .. } => bindings.iter().any(|(_, _, local)| owns(local)),
        // A binding filled with the payload's address holds a borrow: the option
        // behind the reference keeps the owner, exactly as a written `ref` does.
        TPat::OptionTuple { payload, elements, payload_by_ref, binds } => {
            *binds && ((!*payload_by_ref && owns(payload)) || elements.iter().any(|(local, by_ref)| !*by_ref && owns(local)))
        }
        TPat::OptionNested { payload, inner, .. } => owns(payload) || pattern_moves_owned(store, locals, inner),
        // The pointee a reference pattern binds into a local is `Copy` — the
        // checker admits nothing else — so the reference keeps its owner.
        TPat::RefDeref { inner, .. } => pattern_moves_owned(store, locals, inner),
        // `x @ P` binds the whole value into a local and matches `P` against the
        // same place, so the binding's own type is what takes the value over.
        TPat::At { local, inner } => owns(local) || pattern_moves_owned(store, locals, inner),
        // Every alternative binds the same locals out of the same value, so an
        // or-pattern takes the value over when any alternative does.
        TPat::Or(alternatives) => alternatives.iter().any(|alternative| pattern_moves_owned(store, locals, alternative)),
        TPat::Wild | TPat::Bool(_) | TPat::Str(_) | TPat::Int { .. } | TPat::IntRange { .. } | TPat::OptionNone => false,
    }
}

/// Whether any binding in this pattern holds a borrow of the value rather than a
/// copy of it: a written `ref`/`ref mut`, or the by-reference binding rustc's
/// default binding mode gives a payload read through a reference.
///
/// A pattern that holds a borrow is matched against the place the borrow names,
/// because a copy is a different place: a `ref mut` wrote the copy and left the
/// field alone, and a `ref` that outlived the statement that made the copy named
/// storage that copy's release had freed. A pattern with no borrow in it cannot
/// tell a copy from the place, so it keeps the copy — one owner, released once,
/// which is the shape every other pattern here is matched through.
fn pattern_borrows(pattern: &TPat) -> bool {
    match pattern {
        TPat::OptionSome { by_ref, .. } => *by_ref,
        TPat::OptionTuple { payload_by_ref, elements, .. } => {
            *payload_by_ref || elements.iter().any(|(_, by_ref)| *by_ref)
        }
        TPat::Variant { bindings, nested, .. } => {
            bindings.iter().any(|(_, _, by_ref)| *by_ref) || nested.iter().any(|field| pattern_borrows(&field.inner))
        }
        TPat::OptionNested { by_ref, inner, .. } => *by_ref || pattern_borrows(inner),
        // A dereference pattern reads the value where it lives — a written `&` or
        // the binding mode's peel one field in — so it is matched against the
        // place itself and never against a copy of it: a copy of a reference held
        // by a field is the pointer, and the pattern's own test dereferences it.
        TPat::RefDeref { .. } => true,
        TPat::At { inner, .. } => pattern_borrows(inner),
        TPat::Or(alternatives) => alternatives.iter().any(pattern_borrows),
        TPat::Wild
        | TPat::Bind(_)
        | TPat::Bool(_)
        | TPat::Str(_)
        | TPat::Int { .. }
        | TPat::IntRange { .. }
        | TPat::Slice { .. }
        | TPat::OptionNone => false,
    }
}

/// One lexical scope's locals.
struct Scope {
    locals: Vec<Local>,
}

struct Builder<'a> {
    store: &'a Store,
    res: &'a Resolution,
    mir: MirBody,
    current: Bb,
    open: bool,
    /// The span of the expression lowering entered most recently. A body that
    /// cannot be lowered says where it stopped, and the innermost expression is
    /// the one that has no MIR.
    at: Option<busty_span::Span>,
    loops: Vec<LoopTarget>,
    /// The locals each open block declares, outermost first. A block's locals are
    /// dropped when it ends, innermost and reverse declaration order, which is the
    /// order rustc drops them in. A drop is emitted at the code point that reaches
    /// it, so an early exit drops what it leaves behind and the block it left
    /// keeps lowering into a block nothing branches to.
    scopes: Vec<Scope>,
    /// One `bool` local per droppable binding: whether it still holds a value.
    /// rustc calls this a drop flag. It is a runtime value, so a move on one path
    /// and a kept value on another are each right where they happen — the flag is
    /// false on the path that moved, true on the path that did not. A local with
    /// no flag owns nothing that has to ask.
    flags: Vec<Option<Local>>,
    /// The body's live vectors, in declaration order: a `return` from anywhere in
    /// the body frees each of them before the frame goes. A vector whose value was
    /// handed to something else is not here. Vectors carry no drop flag: the flag
    /// path covers box, aggregate and array locals, and a vector freed by both
    /// would be freed twice.
    drops: Vec<VecRelease>,
    /// Every vector this body ever held in a temporary, in the order it was first
    /// held. `drops` is a stack of what is live right now; this is the panic plan's
    /// list, which is read after the whole body is lowered and so cannot use that
    /// stack. A released temporary is still an entry: its words are zero.
    temp_releases: Vec<VecRelease>,
    /// One release cursor per vector binding, `(vector, cursor)`: the index of the
    /// first element the vector still owns. A release advances it *before* running
    /// an element's glue, so a destructor that panics leaves the cursor past
    /// itself and the frame's unwind walk resumes from the element after it.
    release_cursors: Vec<(Local, Local)>,
    /// The temporaries the statement being lowered built, in creation order. A
    /// temporary dies at the end of the enclosing *statement*, not at the
    /// expression that read the value out of it: `match D(7).0 { … }` keeps the
    /// `D(7)` alive through the arm bodies. They are released innermost-last —
    /// reverse creation order — once the statement's own value is complete, and
    /// before any early exit that leaves the statement (`return`, `break`,
    /// `continue`) runs the scopes outside it. Each one carries a drop flag, so a
    /// path that never built it, or that moved it out, does not release it twice.
    temps: Vec<Local>,
    /// The ids of the statements whose lowering is in progress, outermost first.
    statement_ids: Vec<u64>,
    next_statement_id: u64,
    /// Temporaries a nested block a statement was lowered through built, whose
    /// lifetime is that enclosing statement's and not the inner statement's: the
    /// synthesized `let` of `trim_start_matches` binds a `&str` view of a
    /// temporary `String` in a block the caller reads after the block ends, so
    /// releasing it at the inner statement's end frees the bytes the outer call
    /// reads. Each entry names the statement id that releases it.
    statement_temps: Vec<(u64, Local)>,
    /// The scope a `let` initialiser's extended temporary belongs to: the block
    /// the binding is declared in. Set while that initialiser is lowered, because
    /// the drop has to land past the expression the borrow was written in — an
    /// `if` branch or a block inside the initialiser opens a scope of its own, and
    /// a slot released with it would go before the binding is read.
    extended_into: Option<usize>,
    /// Every field move this body lowered: the place the field left, the path to
    /// it from that local, and a `bool` that says whether the move happened on
    /// the path that reaches the drop. rustc releases a partially moved parent's
    /// *remaining* fields and never the taken one — a field with a `Drop` of its
    /// own cannot be emptied in place, and zeroing a `File`'s descriptor would
    /// close descriptor 0 — so the release has to skip exactly the fields a move
    /// took. A compile-time skip is wrong wherever the move is conditional, which
    /// is why the answer is a runtime flag per moved path.
    moved_fields: Vec<(Local, Vec<Projection>, Local)>,
}

/// What a `return`, or the end of a by-value `for`, does with one live vector: its
/// buffer goes, and so does the glue of every element still inside it. A `for`
/// consumes its elements and releases each one where it was bound, so the ones it
/// had already taken are not the vector's any more — `from` is the cursor that says
/// where the untouched tail begins.
#[derive(Clone)]
struct VecRelease {
    local: Local,
    from: Option<Local>,
}

/// A value a format statement built and must release once its bytes have gone out.
enum PendingDrop {
    /// A local holding the value: its own glue runs.
    Value(Local),
    /// A `String`'s buffer, which `DropVec` hands back to the allocator.
    Vec(Place),
}

impl Builder<'_> {
    fn new_block(&mut self) -> Bb {
        self.mir.blocks.push(BasicBlock::default());
        (self.mir.blocks.len() - 1) as Bb
    }

    fn switch_to(&mut self, bb: Bb) {
        self.current = bb;
        self.open = true;
    }

    /// Close the current block. A block that is already closed keeps its
    /// terminator: that only happens on a path the checker has already typed as
    /// diverging, and overwriting it would make dead code reachable.
    fn terminate(&mut self, terminator: Terminator) {
        if !self.open {
            return;
        }
        // A `return` from inside a block still ends the frame the vectors live in,
        // so each live one is freed on the way out. The block is still open here,
        // which is what puts the frees before the terminator rather than after it.
        if matches!(terminator, Terminator::Return(_)) {
            for release in self.drops.clone() {
                let base = Place { local: release.local, projections: Vec::new() };
                let from = self.release_from(&base, release.from);
                // An array's own storage is what its release walks, so the elements
                // still in it go through their glue and nothing goes back to the
                // allocator.
                let statement = match self.mir.locals.get(release.local.0 as usize) {
                    Some(Ty::Array { .. }) => Statement::DropArray { base, from },
                    _ => Statement::DropVec { base, from },
                };
                self.emit(statement);
            }
        }
        if let Some(block) = self.mir.blocks.get_mut(self.current as usize) {
            block.terminator = Some(terminator);
        }
        self.open = false;
    }

    fn emit(&mut self, statement: Statement) {
        if !self.open {
            return;
        }
        if let Some(block) = self.mir.blocks.get_mut(self.current as usize) {
            block.statements.push(statement);
        }
    }

    /// Where an index check sits: rustc reports the `[`, and neither the index
    /// expression's span (which starts at its base) nor the place a write goes
    /// through carries the bracket. The byte `bracket_after` names is the base's
    /// end and the one `bracket_before` names is the byte before the index — both
    /// the bracket's own whenever the source writes it without a space, which is
    /// the spelling every corpus case and every diagnostic uses.
    fn bracket_after(base: busty_span::Span) -> busty_span::Span {
        busty_span::Span::new(base.file, base.hi(), 0)
    }

    fn bracket_before(index: busty_span::Span) -> busty_span::Span {
        busty_span::Span::new(index.file, index.lo.saturating_sub(1), 0)
    }

    /// The statement just emitted can end the process at run time, and this is
    /// the expression the reader has to open to see why: the guard's frame names
    /// it, and nothing below this layer knows the span.
    fn panics_at(&mut self, at: busty_span::Span) {
        if !self.open {
            return;
        }
        let Some(block) = self.mir.blocks.get(self.current as usize) else { return };
        let Some(stmt) = block.statements.len().checked_sub(1) else { return };
        self.mir.panics.push(PanicSite { block: self.current, stmt: stmt as u32, at, place: None });
    }

    /// Lower one pass over a formatting expression's pieces into `formatter`:
    /// one intrinsic per literal, argument and spec. `write!` over a crate's own
    /// `fmt::Write` sink calls this once per piece against a buffer of its own,
    /// so both paths write the same bytes through the same leaves.
    fn lower_parts(
        &mut self,
        formatter: Operand,
        parts: &[TFmtPart],
        pending: &mut Vec<PendingDrop>,
    ) -> Result<(), ()> {
        for part in parts {
            match part {
                TFmtPart::Pending { .. } => return Err(()),
                TFmtPart::Spec { spec, inner } => {
                    self.lower_spec_part(formatter, spec, inner, pending)?;
                }
                TFmtPart::Char { expr, spec } => {
                    let value = self.lower_expr(expr)?;
                    let mut args = vec![formatter, value];
                    for word in spec.record(0) {
                        args.push(Operand::Int(i128::from(word), Ty::Int(IntTy::I32)));
                    }
                    self.intrinsic(Intrinsic::WriteCharSpec, args);
                }
                TFmtPart::Lit(text) => {
                    let index = self.mir.literals.len() as u32;
                    self.mir.literals.push(Literal::text(text));
                    let segment = self.temp(Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false, raw: false });
                    self.assign(segment, Rvalue::StrLit { index, len: text.len() as u64 });
                    self.intrinsic(Intrinsic::Append, vec![formatter, Operand::Copy(segment)]);
                }
                TFmtPart::Int { expr: value, unsigned } => {
                    let operand = self.lower_expr(value)?;
                    let which = if *unsigned { Intrinsic::WriteUint } else { Intrinsic::WriteInt };
                    self.intrinsic(which, vec![formatter, operand]);
                }
                TFmtPart::Bool(value) => {
                    let operand = self.lower_expr(value)?;
                    self.intrinsic(Intrinsic::WriteBool, vec![formatter, operand]);
                }
                TFmtPart::Float { expr: value, debug } => {
                    let operand = self.lower_expr(value)?;
                    let which = if *debug { Intrinsic::WriteFloatDebug } else { Intrinsic::WriteFloat };
                    self.intrinsic(which, vec![formatter, operand]);
                }
                // `{:?}` on a `Result`: the tag picks the arm, the payload is
                // written through its own parts. The payloads are read out of
                // the held value — a `Result` argument is borrowed, so the
                // value is materialised once into the same local both arms read.
                TFmtPart::ResultDbg { expr: value, ok_ty, err_ty } => {
                    // A `{:?}` borrows its argument: a binding keeps the value
                    // it holds, and a temporary the statement built is released
                    // once the bytes are out. Reading it through the move path
                    // emptied the vector it printed — `{:?}` of a `Vec` left the
                    // binding with length 0.
                    let held = self.fmt_argument(value, pending)?;
                    let place = Place { local: held, projections: Vec::new() };
                    // The payload is read out of the one local the whole value
                    // was materialised into. Read from the argument expression
                    // instead, a `Result` the statement built was *re-evaluated*
                    // per arm — `println!("{:?}", f())` ran `f` twice — and the
                    // copy each read took was a second owner of whatever the
                    // payload held.
                    let held_value = TExpr { ty: value.ty, span: value.span, kind: TExprKind::Local(held.0) };
                    let prelude = self.store.prelude.ok_or(())?;
                    let ok_slot = self.payload_slot(value.ty, prelude.ok)?;
                    let err_slot = self.payload_slot(value.ty, prelude.err)?;
                    let tag = self.temp(Ty::Int(IntTy::I32));
                    self.assign(tag, Rvalue::Discriminant(place.clone()));
                    let is_ok = self.temp(Ty::Bool);
                    self.assign(is_ok, Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(prelude.ok as i128, Ty::Int(IntTy::I32))));
                    let ok_bb = self.new_block();
                    let err_bb = self.new_block();
                    let join = self.new_block();
                    self.terminate(Terminator::Switch { cond: Operand::Copy(is_ok), then_bb: ok_bb, else_bb: err_bb });
                    self.switch_to(ok_bb);
                    self.append_lit(formatter, "Ok(");
                    let pretty = self.alternate_here(formatter);
                    let kind_enter = self.new_block();
                    let ok_body = self.new_block();
                    self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: kind_enter, else_bb: ok_body });
                    self.switch_to(kind_enter);
                    self.pretty_indent(formatter, 1);
                    self.pretty_break(formatter);
                    self.terminate(Terminator::Goto(ok_body));
                    self.switch_to(ok_body);
                    let payload = TExpr { ty: *ok_ty, span: value.span, kind: TExprKind::ReadField { base: Box::new(held_value.clone()), deref: false, index: ok_slot } };
                    let payload_op = self.lower_expr(&payload)?;
                    // A `String` payload borrows here; a numeric one lowers plain.
                    self.write_debug_payload(formatter, payload_op, *ok_ty)?;
                    let ok_close = self.new_block();
                    let ok_plain = self.new_block();
                    self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: ok_close, else_bb: ok_plain });
                    self.switch_to(ok_plain);
                    self.append_lit(formatter, ")");
                    self.terminate(Terminator::Goto(join));
                    self.switch_to(ok_close);
                    self.append_lit(formatter, ",");
                    self.pretty_indent(formatter, -1);
                    self.pretty_break(formatter);
                    self.append_lit(formatter, ")");
                    self.terminate(Terminator::Goto(join));
                    self.switch_to(err_bb);
                    self.append_lit(formatter, "Err(");
                    let pretty = self.alternate_here(formatter);
                    let err_enter = self.new_block();
                    let err_body = self.new_block();
                    self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: err_enter, else_bb: err_body });
                    self.switch_to(err_enter);
                    self.pretty_indent(formatter, 1);
                    self.pretty_break(formatter);
                    self.terminate(Terminator::Goto(err_body));
                    self.switch_to(err_body);
                    let payload = TExpr { ty: *err_ty, span: value.span, kind: TExprKind::ReadField { base: Box::new(held_value.clone()), deref: false, index: err_slot } };
                    let payload_op = self.lower_expr(&payload)?;
                    self.write_debug_payload(formatter, payload_op, *err_ty)?;
                    let err_close = self.new_block();
                    let err_plain = self.new_block();
                    self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: err_close, else_bb: err_plain });
                    self.switch_to(err_plain);
                    self.append_lit(formatter, ")");
                    self.terminate(Terminator::Goto(join));
                    self.switch_to(err_close);
                    self.append_lit(formatter, ",");
                    self.pretty_indent(formatter, -1);
                    self.pretty_break(formatter);
                    self.append_lit(formatter, ")");
                    self.terminate(Terminator::Goto(join));
                    self.switch_to(join);
                }
                TFmtPart::VecDbg { expr: value, elem } | TFmtPart::SliceDbg { expr: value, elem } => {
                    // `[a, b, c]`: MIR has no phi nodes, so the loop is built
                    // the way `lower_option_map` builds its arms — a head
                    // block, a body block that leaves its tail in locals the
                    // head re-reads, and a done block. The index and the
                    // first-flag are locals assigned before the head and
                    // after each element; the head joins them by reading the
                    // locals (a back-edge in this IR is a Goto to the head,
                    // and locals carry the state across it, as a `for` loop's
                    // counter does).
                    // A `{:?}` borrows its argument: a binding keeps the value
                    // it holds, and a temporary the statement built is released
                    // once the bytes are out. Reading it through the move path
                    // emptied the vector it printed — `{:?}` of a `Vec` left the
                    // binding with length 0.
                    let held = self.fmt_argument(value, pending)?;
                    let place = Place { local: held, projections: Vec::new() };
                    self.write_slice_debug(formatter, place, *elem)?;
                }
                TFmtPart::OptionDbg { expr: value, elem } => {
                    // A `{:?}` borrows its argument: a binding keeps the value
                    // it holds, and a temporary the statement built is released
                    // once the bytes are out. Reading it through the move path
                    // emptied the vector it printed — `{:?}` of a `Vec` left the
                    // binding with length 0.
                    let held = self.fmt_argument(value, pending)?;
                    let set = self.temp(Ty::Bool);
                    self.assign(set, Rvalue::OptionTag { value: Place::of(held), negated: false });
                    let some_bb = self.new_block();
                    let none_bb = self.new_block();
                    let join = self.new_block();
                    self.terminate(Terminator::Switch { cond: Operand::Copy(set), then_bb: some_bb, else_bb: none_bb });
                    self.switch_to(some_bb);
                    self.append_lit(formatter, "Some(");
                    let pretty = self.alternate_here(formatter);
                    let enter = self.new_block();
                    let body = self.new_block();
                    self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: enter, else_bb: body });
                    self.switch_to(enter);
                    self.pretty_indent(formatter, 1);
                    self.pretty_break(formatter);
                    self.terminate(Terminator::Goto(body));
                    self.switch_to(body);
                    // An `OptRef` is `{ i1, ptr }`: its payload is the address of
                    // the element, so the slot that receives it is a reference's
                    // and the value printed is the one it names. Storing the
                    // address into an element-sized slot sized the *read* by the
                    // element, so `{:?}` of an `Option<&u8>` was an eight-byte
                    // store into one byte (a hard `BUSTY001`) and `{:?}` of an
                    // `Option<&i64>` passed only because the element happened to be
                    // pointer-wide.
                    let (payload_ty, borrowed) = match value.ty {
                        Ty::OptRef { elem, mutable, raw } => (Ty::optref_payload(elem, mutable, raw), true),
                        _ => (elem.ty(self.store), false),
                    };
                    let payload = self.temp(payload_ty);
                    self.assign(payload, Rvalue::OptionPayload(Place::of(held)));
                    // A payload that is itself a reference — `Option<&T>` where the
                    // element row is a reference — prints the value behind it too:
                    // rustc writes `Some(10)`, and an address is not that.
                    let behind = match borrowed {
                        true => None,
                        false => elem.pointee(self.store),
                    };
                    match (borrowed, elem) {
                        // A struct's Debug is a `fmt` call that borrows the value,
                        // and the payload *is* the address that names it, so the
                        // reference is the argument: nothing is copied, and a
                        // struct holding heap memory is formatted where it lives.
                        (true, ElemTy::Adt(def)) => {
                            self.write_adt_debug(formatter, Operand::Copy(payload), *def)?
                        }
                        (true, _) => {
                            let read = self.temp(elem.ty(self.store));
                            self.assign(read, Rvalue::Deref(Operand::Copy(payload)));
                            self.write_debug_payload(formatter, Operand::Copy(read), elem.ty(self.store))?;
                        }
                        (false, _) => match behind {
                            Some(behind) => {
                                let read = self.temp(behind.ty(self.store));
                                self.assign(read, Rvalue::Deref(Operand::Copy(payload)));
                                self.write_debug_payload(formatter, Operand::Copy(read), behind.ty(self.store))?;
                            }
                            None => self.write_debug_payload(formatter, Operand::Copy(payload), elem.ty(self.store))?,
                        },
                    }
                    let close = self.new_block();
                    let plain = self.new_block();
                    self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: close, else_bb: plain });
                    self.switch_to(plain);
                    self.append_lit(formatter, ")");
                    self.terminate(Terminator::Goto(join));
                    self.switch_to(close);
                    self.append_lit(formatter, ",");
                    self.pretty_indent(formatter, -1);
                    self.pretty_break(formatter);
                    self.append_lit(formatter, ")");
                    self.terminate(Terminator::Goto(join));
                    self.switch_to(none_bb);
                    self.append_lit(formatter, "None");
                    self.terminate(Terminator::Goto(join));
                    self.switch_to(join);
                }
                // `{:?}` on a `BTreeMap`: `{k: v, ...}` in the table's key order,
                // each key and value written through its own `Debug`.
                TFmtPart::BTreeMapDbg { expr: value, key_ref, value_ref } => {
                    let held = self.fmt_argument(value, pending)?;
                    self.write_btree_map_debug(formatter, held, *key_ref, *value_ref)?;
                }
                // `{:?}` on a `BTreeMap` walk: the entries between its two
                // cursors, as a plain `[a, b]` list.
                TFmtPart::BTreeWalkDbg { expr: value, walk, map_ty, key_ref, value_ref } => {
                    let held = self.fmt_argument(value, pending)?;
                    self.write_btree_walk_debug(formatter, held, *walk, *map_ty, *key_ref, *value_ref)?;
                }
                // A tuple's `{:?}` in the alternate form: `(`, then one member per
                // indented line and a comma after each, which for a one-element
                // tuple is the comma the plain form writes too.
                TFmtPart::TupleOpen => {
                    self.append_lit(formatter, "(");
                    let pretty = self.new_block();
                    let plain = self.new_block();
                    let after = self.new_block();
                    let on = self.alternate_here(formatter);
                    self.terminate(Terminator::Switch { cond: Operand::Copy(on), then_bb: pretty, else_bb: plain });
                    self.switch_to(pretty);
                    self.pretty_indent(formatter, 1);
                    self.terminate(Terminator::Goto(after));
                    self.switch_to(plain);
                    self.terminate(Terminator::Goto(after));
                    self.switch_to(after);
                }
                TFmtPart::TupleField { first } => {
                    let pretty = self.new_block();
                    let plain = self.new_block();
                    let after = self.new_block();
                    let on = self.alternate_here(formatter);
                    self.terminate(Terminator::Switch { cond: Operand::Copy(on), then_bb: pretty, else_bb: plain });
                    self.switch_to(pretty);
                    if !*first {
                        self.append_lit(formatter, ",");
                    }
                    self.pretty_break(formatter);
                    self.terminate(Terminator::Goto(after));
                    self.switch_to(plain);
                    if !*first {
                        self.append_lit(formatter, ", ");
                    }
                    self.terminate(Terminator::Goto(after));
                    self.switch_to(after);
                }
                TFmtPart::TupleClose { len } => {
                    let pretty = self.new_block();
                    let plain = self.new_block();
                    let after = self.new_block();
                    let on = self.alternate_here(formatter);
                    self.terminate(Terminator::Switch { cond: Operand::Copy(on), then_bb: pretty, else_bb: plain });
                    self.switch_to(pretty);
                    self.append_lit(formatter, ",");
                    self.pretty_indent(formatter, -1);
                    self.pretty_break(formatter);
                    self.append_lit(formatter, ")");
                    self.terminate(Terminator::Goto(after));
                    self.switch_to(plain);
                    if *len == 1 {
                        self.append_lit(formatter, ",");
                    }
                    self.append_lit(formatter, ")");
                    self.terminate(Terminator::Goto(after));
                    self.switch_to(after);
                }
                // The `#` flag of the argument whose parts follow: the sink is
                // where a container's walk and a derived `Debug` read it.
                TFmtPart::SetAlt(on) => {
                    self.intrinsic(Intrinsic::SetAlternate, vec![formatter, Operand::Bool(*on)]);
                }
                TFmtPart::Ptr(value) => {
                    let operand = self.lower_expr(value)?;
                    self.intrinsic(Intrinsic::WritePtr, vec![formatter, operand]);
                }
                TFmtPart::Str(value) => {
                    let operand = self.lower_expr(value)?;
                    self.intrinsic(Intrinsic::WriteStr, vec![formatter, operand]);
                }
                TFmtPart::StrDebug(value) => {
                    let operand = self.lower_expr(value)?;
                    self.intrinsic(Intrinsic::WriteStrDebug, vec![formatter, operand]);
                }
                // This build's `String`: its buffer and length are the two words
                // `write_str` takes. A value that is not a place is put in a
                // temporary first, and the temporary's buffer goes back to the
                // allocator when the argument has been written — otherwise a
                // `println!("{}", make())` would leak one buffer per call.
                TFmtPart::OwnedStr { expr: value, debug } => {
                    let (place, owned) = match self.owner_place(value)? {
                        Some(place) => (place, false),
                        None => {
                            let operand = self.lower_expr(value)?;
                            let temp = self.temp(Ty::String);
                            self.assign(temp, Rvalue::Use(operand));
                            (Place { local: temp, projections: Vec::new() }, true)
                        }
                    };
                    let view = self.temp(Ty::Str);
                    self.assign(view, Rvalue::StringView(place.clone()));
                    let which = if *debug { Intrinsic::WriteStrDebug } else { Intrinsic::WriteStr };
                    self.intrinsic(which, vec![formatter, Operand::Copy(view)]);
                    if owned {
                        pending.push(PendingDrop::Vec(place));
                    }
                }
                TFmtPart::StringValue { expr: value, debug } => {
                    let operand = self.lower_expr(value)?;
                    let which = if *debug { Intrinsic::WriteStringDebug } else { Intrinsic::WriteString };
                    self.intrinsic(which, vec![formatter, operand]);
                }
                // A dispatch through the object's table: the value is already the
                // pair the method's `&self` is the first word of, so nothing is
                // borrowed here.
                TFmtPart::Dyn { slot, sig, expr: value, ret } => {
                    let (operand, owned_temp) = self.lower_dyn_receiver(value)?;
                    let result = self.temp(*ret);
                    self.assign(
                        result,
                        Rvalue::Call {
                            callee: Callee::Vtable { slot: *slot, sig: *sig },
                            args: vec![operand, formatter],
                        },
                    );
                    // An object this argument built is the statement's allocation,
                    // released once its bytes have gone out.
                    if let Some(local) = owned_temp {
                        pending.push(PendingDrop::Value(local));
                    }
                    self.note_fmt_result(formatter, result, *ret);
                }
                // A type's own `{}` reaches its `fmt`, which borrows the value: a
                // binding keeps the value it holds (`rustc` drops it where it was
                // declared), and a temporary this statement built is released once
                // the bytes are out. Reading a binding through the move-clearing
                // path here cleared its drop flag and leaked the value.
                TFmtPart::Call { callee, expr: value, ret, .. } => {
                    // A reference formats as its pointee (`&&str` is a `&str`), and
                    // the pointee is read through the reference before it is
                    // formatted. `fmt` borrows its receiver, so when the reference
                    // names a place the borrow takes the pointee's own address:
                    // copying the pointee out first would hand `fmt` a second owner
                    // of whatever the pointee holds, and the statement's release of
                    // that copy would free what the original still owns.
                    let reference = match (&value.kind, value.ty) {
                        // An element read out of a sequence: `println!("{:?}", v[0])`
                        // is `Deref(IndexRef)` — the address of the slot, then the
                        // pointee. The borrow is that address, so the element is
                        // formatted where the sequence holds it. Copying the pointee
                        // out first made the statement the owner of a buffer the
                        // vector still names, and the vector's own release freed it
                        // again: `free(): double free detected in tcache 2`.
                        (TExprKind::Deref(inner), Ty::Adt(def))
                            if matches!(inner.kind, TExprKind::IndexRef { .. }) =>
                        {
                            let TExprKind::IndexRef { base, index, .. } = &inner.kind else {
                                unreachable!("guarded above")
                            };
                            let base = self.place(base);
                            let index = self.lower_expr(index)?;
                            let address = self.temp(inner.ty);
                            self.assign(address, Rvalue::ElementRef { base, index });
                            let element = Place { local: address, projections: vec![Projection::Deref] };
                            let reference = self.temp(Ty::Ref { def, mutable: false });
                            self.assign(reference, Rvalue::Borrow(element));
                            Operand::Copy(reference)
                        }
                        (TExprKind::Deref(inner), Ty::Adt(def)) if self.is_place_expr(inner) => {
                            let mut place = self.receiver_place(inner)?.0;
                            place.projections.push(Projection::Deref);
                            let reference = self.temp(Ty::Ref { def, mutable: false });
                            self.assign(reference, Rvalue::Borrow(place));
                            Operand::Copy(reference)
                        }
                        (TExprKind::Read { place }, Ty::Adt(def)) => {
                            let place = self.place(place);
                            let reference = self.temp(Ty::Ref { def, mutable: false });
                            self.assign(reference, Rvalue::Borrow(place));
                            Operand::Copy(reference)
                        }
                        _ => {
                            let (operand, holder) = self.lower_fmt_argument(value)?;
                            if let Some(local) = holder {
                                pending.push(PendingDrop::Value(local));
                            }
                            self.borrow_adt(operand, value.ty)?
                        }
                    };
                    let result = self.temp(*ret);
                    self.assign(result, Rvalue::Call { callee: Callee::Func(*callee), args: vec![reference, formatter] });
                    self.note_fmt_result(formatter, result, *ret);
                }
                TFmtPart::Bound { trait_def, slot, expr: value, ret } => {
                    // A reference formats as its pointee (`&&str` is a `&str`), and
                    // the pointee is read through the reference before it is
                    // formatted. `fmt` borrows its receiver, so when the reference
                    // names a place the borrow takes the pointee's own address:
                    // copying the pointee out first would hand `fmt` a second owner
                    // of whatever the pointee holds, and the statement's release of
                    // that copy would free what the original still owns.
                    let reference = match (&value.kind, value.ty) {
                        // An element read out of a sequence: `println!("{:?}", v[0])`
                        // is `Deref(IndexRef)` — the address of the slot, then the
                        // pointee. The borrow is that address, so the element is
                        // formatted where the sequence holds it. Copying the pointee
                        // out first made the statement the owner of a buffer the
                        // vector still names, and the vector's own release freed it
                        // again: `free(): double free detected in tcache 2`.
                        (TExprKind::Deref(inner), Ty::Adt(def))
                            if matches!(inner.kind, TExprKind::IndexRef { .. }) =>
                        {
                            let TExprKind::IndexRef { base, index, .. } = &inner.kind else {
                                unreachable!("guarded above")
                            };
                            let base = self.place(base);
                            let index = self.lower_expr(index)?;
                            let address = self.temp(inner.ty);
                            self.assign(address, Rvalue::ElementRef { base, index });
                            let element = Place { local: address, projections: vec![Projection::Deref] };
                            let reference = self.temp(Ty::Ref { def, mutable: false });
                            self.assign(reference, Rvalue::Borrow(element));
                            Operand::Copy(reference)
                        }
                        (TExprKind::Deref(inner), Ty::Adt(def)) if self.is_place_expr(inner) => {
                            let mut place = self.receiver_place(inner)?.0;
                            place.projections.push(Projection::Deref);
                            let reference = self.temp(Ty::Ref { def, mutable: false });
                            self.assign(reference, Rvalue::Borrow(place));
                            Operand::Copy(reference)
                        }
                        (TExprKind::Read { place }, Ty::Adt(def)) => {
                            let place = self.place(place);
                            let reference = self.temp(Ty::Ref { def, mutable: false });
                            self.assign(reference, Rvalue::Borrow(place));
                            Operand::Copy(reference)
                        }
                        _ => {
                            let (operand, holder) = self.lower_fmt_argument(value)?;
                            if let Some(local) = holder {
                                pending.push(PendingDrop::Value(local));
                            }
                            self.borrow_adt(operand, value.ty)?
                        }
                    };
                    let result = self.temp(*ret);
                    self.assign(result, Rvalue::Call { callee: Callee::Bound { trait_def: *trait_def, slot: *slot, self_ty: value.ty }, args: vec![reference, formatter] });
                    self.note_fmt_result(formatter, result, *ret);
                }
            }
        }
        Ok(())
    }

    /// Note on `formatter` whether an argument's own `fmt` body answered `Err`.
    ///
    /// rustc's formatter hands each `Err` back as the write's own answer and the
    /// macro's body branches on it, so a `Display` impl that refuses stops the
    /// text where it refused. This build's leaves answer nothing, so the fact is
    /// kept at the sink — which takes no further bytes — and read back into the
    /// `Arguments` that `fmt::write` answers from.
    ///
    /// The `Err` arm is the one the enum declares, found by name rather than
    /// assumed, and a result type that is not an enum with one is a write whose
    /// failures this build does not model.
    fn note_fmt_result(&mut self, formatter: Operand, result: Local, ret: Ty) {
        let Ty::Adt(def) = ret else { return };
        let Some(err) = self
            .res
            .adt(def)
            .and_then(|adt| adt.variants.iter().position(|variant| variant.name == "Err"))
            .map(|tag| tag as u32)
        else {
            return;
        };
        let tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(tag, Rvalue::Discriminant(Place { local: result, projections: Vec::new() }));
        let refused = self.temp(Ty::Bool);
        self.assign(
            refused,
            Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(i128::from(err), Ty::Int(IntTy::I32))),
        );
        let stop = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(refused), then_bb: stop, else_bb: join });
        self.switch_to(stop);
        self.intrinsic(Intrinsic::Fail, vec![formatter]);
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
    }

    /// The value a formatting macro answers when its sink cannot fail: `Ok(())`
    /// of the nominal `fmt::Result`, in a local of the expression's own type.
    fn fmt_ok(&mut self, ty: Ty) -> Operand {
        let value = self.temp(ty);
        let ok = match ty {
            Ty::Adt(def) => self
                .res
                .adt(def)
                .and_then(|adt| adt.variants.iter().position(|variant| variant.name == "Ok"))
                .unwrap_or(0) as u32,
            _ => 0,
        };
        self.assign(value, Rvalue::Aggregate { variant: Some(ok), fields: vec![Operand::Unit] });
        Operand::Copy(value)
    }

    /// Note on `refused` whether a sink's own `write_str` answered `Err`.
    ///
    /// The `Err` variant is the one the result enum declares, found by name the
    /// way [`Self::note_fmt_result`] finds it. A sink whose answers this build
    /// does not model leaves the flag alone, which is the `Ok` the writes were
    /// assumed to be.
    fn mark_sink_refused(&mut self, result: Local, ret: Ty, refused: Local) {
        let Ty::Adt(def) = ret else { return };
        let Some(err) = self.res.adt(def).and_then(|adt| adt.variants.iter().position(|variant| variant.name == "Err")).map(|tag| tag as u32) else {
            return;
        };
        let tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(tag, Rvalue::Discriminant(Place { local: result, projections: Vec::new() }));
        let failed = self.temp(Ty::Bool);
        self.assign(failed, Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(i128::from(err), Ty::Int(IntTy::I32))));
        let set = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(failed), then_bb: set, else_bb: join });
        self.switch_to(set);
        self.assign(refused, Rvalue::Use(Operand::Bool(true)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
    }

    /// The `fmt::Result` a sink's pieces answer: `Ok(())` when none refused, and
    /// the enum's own `Err` variant when one did — the answer rustc's `write!`
    /// hands back, since `write!` *is* `write_fmt` there.
    fn fmt_result(&mut self, ty: Ty, refused: Local) -> Operand {
        let (ok, err) = match ty {
            Ty::Adt(def) => match self.res.adt(def) {
                Some(adt) => (
                    adt.variants.iter().position(|variant| variant.name == "Ok").unwrap_or(0) as u32,
                    adt.variants.iter().position(|variant| variant.name == "Err").unwrap_or(0) as u32,
                ),
                None => (0, 0),
            },
            _ => (0, 0),
        };
        let value = self.temp(ty);
        let refused_bb = self.new_block();
        let ok_bb = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(refused), then_bb: refused_bb, else_bb: ok_bb });
        self.switch_to(refused_bb);
        self.assign(value, Rvalue::Aggregate { variant: Some(err), fields: vec![Operand::Unit] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(ok_bb);
        self.assign(value, Rvalue::Aggregate { variant: Some(ok), fields: vec![Operand::Unit] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Operand::Copy(value)
    }

    /// A `&mut Formatter` over a sink of this expression's own: `kind` 0 is the
    /// in-memory buffer `format!` takes its text from, 1 stdout and 2 stderr.
    fn open_sink(&mut self, kind: i64, formatter: Ty) -> Result<Operand, ()> {
        let handle = self.temp(Ty::Int(IntTy::I64));
        self.assign(handle, Rvalue::Call {
            callee: Callee::Intrinsic(Intrinsic::Open),
            args: vec![Operand::Int(i128::from(kind), Ty::Int(IntTy::I64))],
        });
        let value = self.temp(formatter);
        self.assign(value, Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(handle)] });
        let Ty::Adt(def) = formatter else { return Err(()) };
        let reference = self.temp(Ty::Ref { def, mutable: true });
        self.assign(reference, Rvalue::Borrow(Place { local: value, projections: Vec::new() }));
        Ok(Operand::Copy(reference))
    }

    /// Lower one formatting expression into the intrinsic writes it becomes: the
    /// sink it owns or the writer it was handed, then one call per literal or
    /// argument, then a flush (or a `take` for `format!`).
    fn lower_fmt(&mut self, expr: &TExpr, target: &TFmtTarget, parts: &[TFmtPart]) -> Result<Operand, ()> {
        // Values this statement builds for an argument and nothing else names: a
        // `{}` of a temporary, a `String` a call returned, a `Box<dyn Display>` an
        // expression built. rustc releases each at the end of the statement, which
        // is *after* the formatter has written its bytes — releasing one here, at
        // the call, prints its destructor ahead of the text it was formatted into.
        let mut pending: Vec<PendingDrop> = Vec::new();
        // `write!` over a crate's own `fmt::Write` sink: each piece is formatted
        // into a buffer of its own and handed to the sink's own `write_str`, which
        // is the granularity rustc's adapter writes at — a sink that brackets each
        // call sees one call per literal and per argument under rustc too. A piece
        // that formats to nothing (an empty literal) writes nothing, so a sink is
        // not called with an empty string it would not see from rustc.
        if let TFmtTarget::WriteSink { writer, write_str, formatter, ref_ty, .. } = target {
            // The sink is the writer the program named: rustc hands `write_fmt` a
            // `&mut W`, so a writer declared by value is borrowed in place here,
            // and one already written `&mut w` stands as it is.
            let sink = match writer.ty {
                Ty::Ref { mutable: true, .. } | Ty::RefTo { mutable: true, .. } | Ty::ParamRef { mutable: true, .. } => {
                    self.lower_expr(writer)?
                }
                _ => {
                    let place = self.place_of_expr(writer).ok_or(())?;
                    let reference = self.temp(*ref_ty);
                    self.assign(reference, Rvalue::Borrow(place));
                    Operand::Copy(reference)
                }
            };
            // The `#` an argument was written under travels piece by piece: a
            // `SetAlt` is not a piece of its own — a sink that brackets each call
            // would see a write of nothing, which rustc never makes — so it sets
            // the flag for the pieces that follow, on each buffer they are
            // formatted into.
            let mut alt = false;
            // Whether any piece's `write_str` answered `Err`. The pieces are still
            // written in full — this build's `Arguments` is one string per piece
            // rather than rustc's piece-at-a-time adapter, which the corpus README
            // names — but the *answer* is rustc's: a refused sink makes `write!`
            // `Err`, and a caller that branches on it reads the truth.
            let refused = self.temp(Ty::Bool);
            self.assign(refused, Rvalue::Use(Operand::Bool(false)));
            for part in parts {
                if let TFmtPart::SetAlt(on) = part {
                    alt = *on;
                    continue;
                }
                let buffer = self.open_sink(0, *formatter)?;
                if alt {
                    self.intrinsic(Intrinsic::SetAlternate, vec![buffer, Operand::Bool(true)]);
                }
                self.lower_parts(buffer, std::slice::from_ref(part), &mut pending)?;
                let text = self.temp(Ty::String);
                self.assign(text, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::TakeString), args: vec![buffer] });
                let view = self.temp(Ty::Str);
                self.assign(view, Rvalue::StringView(Place { local: text, projections: Vec::new() }));
                let result = self.temp(expr.ty);
                self.assign(
                    result,
                    Rvalue::Call { callee: Callee::Func(*write_str), args: vec![sink.clone(), Operand::Copy(view)] },
                );
                self.mark_sink_refused(result, expr.ty, refused);
            }
            let value = self.fmt_result(expr.ty, refused);
            for drop in pending.into_iter().rev() {
                match drop {
                    PendingDrop::Value(local) => self.emit(Statement::Drop(Place { local, projections: Vec::new() })),
                    PendingDrop::Vec(place) => {
                        let from = self.release_from(&place, None);
                        self.emit(Statement::DropVec { base: place, from });
                    }
                }
            }
            return Ok(value);
        }
        let formatter = match target {
            TFmtTarget::Writer(writer) => self.lower_expr(writer)?,
            TFmtTarget::Sink { kind, formatter, .. } => self.open_sink(*kind, *formatter)?,
            TFmtTarget::Args { formatter } => self.open_sink(0, *formatter)?,
            TFmtTarget::WriteSink { .. } => unreachable!("guarded above"),
        };
        // A `write!` into a formatter is a *nested* format string, and in rustc its
        // placeholders' flags apply to that write alone: the `Arguments` it builds
        // is formatted with its own `{:?}`, so an outer `{:#?}` is still the outer
        // one afterwards. Here the sink is shared, so the flag is saved before the
        // parts and put back after them — without that, the first field a
        // hand-written `Debug` body writes through `write!(f, "{:?}", ..)` cleared
        // the flag and the rest of the struct printed on one line.
        let alt_saved = match target {
            TFmtTarget::Writer(_) => Some(self.alternate_here(formatter)),
            _ => None,
        };
        self.lower_parts(formatter, parts, &mut pending)?;
        if let Some(saved) = alt_saved {
            self.intrinsic(Intrinsic::SetAlternate, vec![formatter, Operand::Copy(saved)]);
        }
        let result = match target {
            // `write!` is `write_fmt` in rustc and answers `fmt::Result`: the writes
            // above cannot fail here, so the value is `Ok(())`.
            TFmtTarget::Writer(_) => self.fmt_ok(expr.ty),
            TFmtTarget::WriteSink { .. } => unreachable!("guarded above"),
            // `format_args!`: the buffer, and the one word it does not carry —
            // whether a `Display` body answered `Err` while it was filled. rustc's
            // `Arguments` reports that through the `Result` its own write hands
            // back; this one has already written, so the sink kept the word and
            // the value carries it to `Write::write_fmt`.
            TFmtTarget::Args { .. } => {
                // Whether the call substituted no argument — the one question
                // `Arguments::as_str` answers, and a property of the call the
                // checker already settled rather than of the value: no piece is an
                // argument, so the text the sink built *is* the format string. The
                // literal is placed in this module's read-only data so the accessor
                // can answer a `&'static str`; the text stays a `String` the value
                // owns, because `write_fmt` and `format` read it whole.
                let mut plain_text = String::new();
                let mut plain = true;
                for part in parts {
                    match part {
                        TFmtPart::Lit(text) => plain_text.push_str(text),
                        _ => {
                            plain = false;
                            break;
                        }
                    }
                }
                let literal = self.temp(Ty::Str);
                let index = self.mir.literals.len() as u32;
                self.mir.literals.push(Literal::text(&plain_text));
                self.assign(literal, Rvalue::StrLit { index, len: plain_text.len() as u64 });
                // Read before the buffer is taken: taking it hands the sink's
                // block to the `String` and frees the sink with it.
                let failed = self.temp(Ty::Bool);
                self.assign(
                    failed,
                    Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::Failed), args: vec![formatter] },
                );
                let text = self.temp(Ty::String);
                self.assign(
                    text,
                    Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::TakeString), args: vec![formatter] },
                );
                let value = self.temp(expr.ty);
                self.assign(
                    value,
                    Rvalue::Aggregate {
                        variant: None,
                        fields: vec![
                            Operand::Copy(text),
                            Operand::Copy(failed),
                            Operand::Bool(plain),
                            Operand::Copy(literal),
                        ],
                    },
                );
                Operand::Copy(value)
            }
            // `format!`: the sink's buffer becomes this build's `String`, which is
            // the type rustc's `format!` answers.
            TFmtTarget::Sink { kind: 0, .. } => {
                let value = self.temp(expr.ty);
                self.assign(
                    value,
                    Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::TakeString), args: vec![formatter] },
                );
                Operand::Copy(value)
            }
            // A print: the sink is opened for this one call, so flushing it and
            // handing it back closes the whole of it — leaving the sink to the
            // allocator leaked one block per `println!`.
            TFmtTarget::Sink { panic: false, .. } => {
                self.intrinsic(Intrinsic::Close, vec![formatter]);
                Operand::Unit
            }
            // A panic writes its message and ends the process: the sink and
            // anything this statement built go with it, and unwinding from here
            // would run destructors rustc does not.
            TFmtTarget::Sink { panic: true, .. } => {
                // The frame goes out before the sink flushes, because the sink's
                // bytes are the message and rustc writes the place first; the note
                // follows the message, and the process ends after it.
                let frame = self.temp(Ty::Unit);
                self.assign(frame, Rvalue::Call { callee: Callee::PanicFrame, args: Vec::new() });
                self.panics_at(expr.span);
                self.intrinsic(Intrinsic::Flush, vec![formatter]);
                let note = self.temp(Ty::Unit);
                self.assign(note, Rvalue::Call { callee: Callee::PanicNote, args: Vec::new() });
                self.intrinsic(Intrinsic::Exit, Vec::new());
                self.terminate(Terminator::Unreachable);
                // The block ends here: a statement after a terminator has no home.
                return Ok(Operand::Unit);
            }
        };
        for drop in pending.into_iter().rev() {
            match drop {
                PendingDrop::Value(local) => {
                    self.emit(Statement::Drop(Place { local, projections: Vec::new() }));
                }
                PendingDrop::Vec(place) => {
                    let from = self.release_from(&place, None);
                    self.emit(Statement::DropVec { base: place, from });
                }
            }
        }
        Ok(result)
    }

    /// The value one `{}` of a type's own `Display`/`Debug` is handed: a binding
    /// or a place is read without moving it, and anything else is built into a
    /// temporary the caller releases once the formatter has written.
    /// The value a `{:?}` prints, in a local the formatting loop can read: a
    /// binding is copied rather than moved, and a value the statement built is
    /// registered for release once its bytes have gone out.
    fn fmt_argument(&mut self, expr: &TExpr, pending: &mut Vec<PendingDrop>) -> Result<Local, ()> {
        let (operand, holder) = self.lower_fmt_argument(expr)?;
        if let Some(local) = holder {
            pending.push(PendingDrop::Value(local));
        }
        Ok(self.materialise(operand, expr.ty))
    }

    fn lower_fmt_argument(&mut self, expr: &TExpr) -> Result<(Operand, Option<Local>), ()> {
        match &expr.kind {
            TExprKind::Local(local) => Ok((Operand::Copy(Local(*local)), None)),
            TExprKind::Read { .. } => Ok((self.lower_expr(expr)?, None)),
            _ => {
                let operand = self.lower_expr(expr)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Use(operand));
                // **A value read out of storage is not this statement's to
                // release.** `{:?}` of a `&` lowers to a deref of the borrow, and
                // the deref's copy carries the pointee's words — for a `Vec`, an
                // `Option<String>` or a tuple holding a `String`, the words of the
                // buffer the storage still owns. Registering that copy emptied the
                // storage when the print finished: `println!("{:?}", &v)` printed
                // the list and then aborted with `free(): double free detected in
                // tcache 2`, and the `&Option<String>` and `&(String, i32)` shapes
                // the same way. The copy is read-only here and its flag says so,
                // exactly as the tuple payload arm's copy does.
                // A field read through a reference is the pointee's storage, not
                // this statement's: `println!("{:?}", find(..).unwrap().args)`
                // copied the vector's words and then released them, freeing the
                // buffer the group still names — the second print of that field
                // read freed memory and the program aborted in `free`.
                if self.read_place(expr)?.is_some() || reads_through_a_reference(expr) {
                    self.set_flag(temp, false);
                    return Ok((Operand::Copy(temp), None));
                }
                Ok((Operand::Copy(temp), Some(temp)))
            }
        }
    }

    /// A literal segment operand for an `Append`, the same temp the `Lit`
    /// part builds.
    /// One placeholder at its spec: the leaf that prints the value, told what the
    /// format string asked for beyond `{}`.
    ///
    /// The spec travels as the twelve `i32`s [`FmtSpec::record`] lays out — the C
    /// runtime's `busty_spec`, in its order — as immediates after the value, and the
    /// backend writes them into a constant record beside the call. The last word is
    /// the value's own width, which only the backend can say (it holds the operand's
    /// type), so it is laid here as `0` and filled in there: a radix other than ten
    /// prints a signed integer's two's complement at the type's width — `ff` for an
    /// `i8` -1, sixteen `f`s for an `i64` -1 — and that is a property of the type,
    /// not of the format string.
    fn lower_spec_part(
        &mut self,
        formatter: Operand,
        spec: &FmtSpec,
        inner: &TFmtPart,
        pending: &mut Vec<PendingDrop>,
    ) -> Result<(), ()> {
        let (leaf, value) = match inner {
            TFmtPart::Int { expr, unsigned } => {
                let which = if *unsigned { Intrinsic::WriteUintSpec } else { Intrinsic::WriteIntSpec };
                (which, self.lower_expr(expr)?)
            }
            TFmtPart::Bool(expr) => (Intrinsic::WriteBoolSpec, self.lower_expr(expr)?),
            TFmtPart::Float { expr, .. } => (Intrinsic::WriteFloatSpec, self.lower_expr(expr)?),
            TFmtPart::Str(expr) | TFmtPart::StrDebug(expr) => {
                (Intrinsic::WriteStrSpec, self.lower_expr(expr)?)
            }
            // A `String` is read through the same two words a `&str` is, and a
            // value the statement built is released once its bytes are out — the
            // same arrangement the unspec'd arm makes.
            TFmtPart::OwnedStr { expr, .. } => {
                let (place, owned) = match self.owner_place(expr)? {
                    Some(place) => (place, false),
                    None => {
                        let operand = self.lower_expr(expr)?;
                        let temp = self.temp(Ty::String);
                        self.assign(temp, Rvalue::Use(operand));
                        (Place { local: temp, projections: Vec::new() }, true)
                    }
                };
                let view = self.temp(Ty::Str);
                self.assign(view, Rvalue::StringView(place.clone()));
                if owned {
                    pending.push(PendingDrop::Vec(place));
                }
                (Intrinsic::WriteStrSpec, Operand::Copy(view))
            }
            // `spec_parts` wraps only the kinds above; anything else would be the
            // checker and lowering disagreeing about what a spec can reach.
            _ => return Err(()),
        };
        let mut args = vec![formatter, value];
        for word in spec.record(0) {
            args.push(Operand::Int(i128::from(word), Ty::Int(IntTy::I32)));
        }
        self.intrinsic(leaf, args);
        Ok(())
    }

    fn append_lit(&mut self, formatter: Operand, text: &str) {
        let lit = self.lit_operand(text);
        self.intrinsic(Intrinsic::Append, vec![formatter, lit]);
    }

    /// Whether this argument asked for the alternate form, in a local the
    /// printer can branch on. Read once per container: the argument's own flag
    /// cannot change while its bytes are being written.
    fn alternate_here(&mut self, formatter: Operand) -> Local {
        let on = self.temp(Ty::Bool);
        self.assign(on, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::Alternate), args: vec![formatter] });
        on
    }

    fn pretty_indent(&mut self, formatter: Operand, delta: i64) {
        self.intrinsic(Intrinsic::PrettyIndent, vec![formatter, Operand::Int(i128::from(delta), Ty::Int(IntTy::I64))]);
    }

    fn pretty_break(&mut self, formatter: Operand) {
        self.intrinsic(Intrinsic::PrettyBreak, vec![formatter]);
    }

    fn lit_operand(&mut self, text: &str) -> Operand {
        let index = self.mir.literals.len() as u32;
        self.mir.literals.push(Literal::text(text));
        let segment = self.temp(Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false, raw: false });
        self.assign(segment, Rvalue::StrLit { index, len: text.len() as u64 });
        Operand::Copy(segment)
    }

    /// Write one already-lowered payload operand with `{:?}`: the shapes the
    /// payload can take here are the primitives a format writes directly. A
    /// payload that needs its own `Debug` impl — a struct — reaches its impl
    /// through the checker-side `Call` part instead, so it never arrives here.
    /// `[a, b, c]` for a slice or a `Vec`, and for a `&[u8]` payload read out of an
    /// `Option`. MIR has no phi nodes, so the loop is built the way
    /// `lower_option_map` builds its arms — a head block, a body block that leaves
    /// its tail in locals the head re-reads, and a done block. The index and the
    /// first-flag are locals assigned before the head and after each element; the
    /// head joins them by reading the locals (a back-edge in this IR is a Goto to
    /// the head, and locals carry the state across it, as a `for` loop's counter
    /// does).
    fn write_slice_debug(&mut self, formatter: Operand, place: Place, elem: busty_store::ElemTy) -> Result<(), ()> {
        self.append_lit(formatter, "[");
        let len = self.temp(Ty::Int(IntTy::Usize));
        self.assign(len, Rvalue::Len(place.clone()));
        // An empty list is `[]` in both forms: rustc's alternate `DebugList`
        // writes no break at all when there are no fields, so `{:#?}` of `[]` is
        // the same two bytes `{:?}` writes.
        let empty = self.temp(Ty::Bool);
        self.assign(empty, Rvalue::Binary(BinOp::Eq, Operand::Copy(len), Operand::Int(0, Ty::Int(IntTy::Usize))));
        let mode_bb = self.new_block();
        let close_bb = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(empty), then_bb: close_bb, else_bb: mode_bb });
        self.switch_to(mode_bb);
        let pretty = self.alternate_here(formatter);
        let wide_bb = self.new_block();
        let narrow_bb = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: wide_bb, else_bb: narrow_bb });
        // The alternate form: one element per line, each followed by a comma, the
        // closing bracket on a line of its own at the depth the list opened at.
        self.switch_to(wide_bb);
        self.pretty_indent(formatter, 1);
        let idx = self.temp(Ty::Int(IntTy::Usize));
        self.assign(idx, Rvalue::Use(Operand::Int(0, Ty::Int(IntTy::Usize))));
        let wide_head = self.new_block();
        let wide_elem = self.new_block();
        let wide_done = self.new_block();
        self.terminate(Terminator::Goto(wide_head));
        self.switch_to(wide_head);
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(idx), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: wide_elem, else_bb: wide_done });
        self.switch_to(wide_elem);
        self.pretty_break(formatter);
        let element = self.temp(elem.ty(self.store));
        self.assign(element, Rvalue::Index { base: place.clone(), index: Operand::Copy(idx) });
        self.write_debug_payload(formatter, Operand::Copy(element), elem.ty(self.store))?;
        self.append_lit(formatter, ",");
        let next = self.temp(Ty::Int(IntTy::Usize));
        self.assign(next, Rvalue::Binary(BinOp::Add, Operand::Copy(idx), Operand::Int(1, Ty::Int(IntTy::Usize))));
        self.assign(idx, Rvalue::Use(Operand::Copy(next)));
        self.terminate(Terminator::Goto(wide_head));
        self.switch_to(wide_done);
        self.pretty_indent(formatter, -1);
        self.pretty_break(formatter);
        self.terminate(Terminator::Goto(close_bb));
        // The plain form: `[a, b, c]`, the separator written between elements.
        self.switch_to(narrow_bb);
        let idx = self.temp(Ty::Int(IntTy::Usize));
        self.assign(idx, Rvalue::Use(Operand::Int(0, Ty::Int(IntTy::Usize))));
        let head_bb = self.new_block();
        let elem_bb = self.new_block();
        let done_bb = self.new_block();
        self.terminate(Terminator::Goto(head_bb));
        self.switch_to(head_bb);
        let has = self.temp(Ty::Bool);
        self.assign(has, Rvalue::Binary(BinOp::Lt, Operand::Copy(idx), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(has), then_bb: elem_bb, else_bb: done_bb });
        self.switch_to(elem_bb);
        let sep_bb = self.new_block();
        let write_bb = self.new_block();
        let nonfirst = self.temp(Ty::Bool);
        self.assign(nonfirst, Rvalue::Binary(BinOp::Gt, Operand::Copy(idx), Operand::Int(0, Ty::Int(IntTy::Usize))));
        self.terminate(Terminator::Switch { cond: Operand::Copy(nonfirst), then_bb: sep_bb, else_bb: write_bb });
        self.switch_to(sep_bb);
        self.append_lit(formatter, ", ");
        self.terminate(Terminator::Goto(write_bb));
        self.switch_to(write_bb);
        let element = self.temp(elem.ty(self.store));
        self.assign(element, Rvalue::Index { base: place.clone(), index: Operand::Copy(idx) });
        self.write_debug_payload(formatter, Operand::Copy(element), elem.ty(self.store))?;
        let next = self.temp(Ty::Int(IntTy::Usize));
        self.assign(next, Rvalue::Binary(BinOp::Add, Operand::Copy(idx), Operand::Int(1, Ty::Int(IntTy::Usize))));
        self.assign(idx, Rvalue::Use(Operand::Copy(next)));
        self.terminate(Terminator::Goto(head_bb));
        self.switch_to(done_bb);
        self.terminate(Terminator::Goto(close_bb));
        self.switch_to(close_bb);
        self.append_lit(formatter, "]");
        // `close_bb` is both the empty list's block and both loops' exit; it ends
        // the part, so a statement after it continues in this block.
        Ok(())
    }

    /// `{:?}` of a `BTreeMap`: rustc's `DebugMap`, `{a: 1, b: 2}` in the table's
    /// key order with each key and value through its own `Debug`. Both forms are
    /// rustc's: the alternate puts one entry per indented line with a trailing
    /// comma, and an empty table is `{}` in either form.
    fn write_btree_map_debug(&mut self, formatter: Operand, held: Local, key_ref: Ty, value_ref: Ty) -> Result<(), ()> {
        let map_ty = self.mir.locals[held.0 as usize];
        let block = self.temp(map_ty);
        self.assign(block, Rvalue::Read(Place { local: held, projections: Vec::new() }));
        let block = Operand::Copy(block);
        let usize_ty = Ty::Int(IntTy::Usize);
        let len = self.temp(usize_ty);
        self.assign(len, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeLen), args: vec![block.clone()] });
        self.append_lit(formatter, "{");
        let pretty = self.alternate_here(formatter);
        let empty = self.temp(Ty::Bool);
        self.assign(empty, Rvalue::Binary(BinOp::Eq, Operand::Copy(len), Operand::Int(0, usize_ty)));
        let close_bb = self.new_block();
        let mode_bb = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(empty), then_bb: close_bb, else_bb: mode_bb });
        self.switch_to(mode_bb);
        // The alternate form indents every entry once; both forms then share one
        // loop, branching only on the separator and the trailing comma.
        let open = self.new_block();
        let loop_bb = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: open, else_bb: loop_bb });
        self.switch_to(open);
        self.pretty_indent(formatter, 1);
        self.terminate(Terminator::Goto(loop_bb));
        self.switch_to(loop_bb);
        let idx = self.temp(usize_ty);
        self.assign(idx, Rvalue::Use(Operand::Int(0, usize_ty)));
        let head = self.new_block();
        let body = self.new_block();
        let done = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(idx), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body, else_bb: done });
        self.switch_to(body);
        let wide_sep = self.new_block();
        let plain_sep = self.new_block();
        let comma_sep = self.new_block();
        let write = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: wide_sep, else_bb: plain_sep });
        self.switch_to(wide_sep);
        self.pretty_break(formatter);
        self.terminate(Terminator::Goto(write));
        self.switch_to(plain_sep);
        let nonfirst = self.temp(Ty::Bool);
        self.assign(nonfirst, Rvalue::Binary(BinOp::Gt, Operand::Copy(idx), Operand::Int(0, usize_ty)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(nonfirst), then_bb: comma_sep, else_bb: write });
        self.switch_to(comma_sep);
        self.append_lit(formatter, ", ");
        self.terminate(Terminator::Goto(write));
        self.switch_to(write);
        self.write_btree_debug_entry(formatter, &block, Operand::Copy(idx), key_ref, value_ref)?;
        let trailing = self.new_block();
        let advance = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: trailing, else_bb: advance });
        self.switch_to(trailing);
        self.append_lit(formatter, ",");
        self.terminate(Terminator::Goto(advance));
        self.switch_to(advance);
        let next = self.temp(usize_ty);
        self.assign(next, Rvalue::Binary(BinOp::Add, Operand::Copy(idx), Operand::Int(1, usize_ty)));
        self.assign(idx, Rvalue::Use(Operand::Copy(next)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(done);
        let close_wide = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: close_wide, else_bb: close_bb });
        self.switch_to(close_wide);
        self.pretty_indent(formatter, -1);
        self.pretty_break(formatter);
        self.terminate(Terminator::Goto(close_bb));
        self.switch_to(close_bb);
        self.append_lit(formatter, "}");
        Ok(())
    }

    /// `{:?}` of a `BTreeMap` walk: rustc's `Debug` for the seven walks is a
    /// list of what the walk would still hand out — a pair for the map's three
    /// entry walks, the key or the value for the column walks. The walk's three
    /// words are its block and the two cursors, so the range is `at..end`.
    fn write_btree_walk_debug(
        &mut self,
        formatter: Operand,
        held: Local,
        walk: busty_typeck::BTreeWalk,
        map_ty: Ty,
        key_ref: Ty,
        value_ref: Ty,
    ) -> Result<(), ()> {
        use busty_typeck::BTreeWalk;
        let usize_ty = Ty::Int(IntTy::Usize);
        let block = self.temp(map_ty);
        self.assign(block, Rvalue::Read(Place { local: held, projections: vec![Projection::Field(0)] }));
        let block = Operand::Copy(block);
        let at = self.temp(usize_ty);
        self.assign(at, Rvalue::Read(Place { local: held, projections: vec![Projection::Field(1)] }));
        let end = self.temp(usize_ty);
        self.assign(end, Rvalue::Read(Place { local: held, projections: vec![Projection::Field(2)] }));
        self.append_lit(formatter, "[");
        let idx = self.temp(usize_ty);
        self.assign(idx, Rvalue::Use(Operand::Copy(at)));
        let head = self.new_block();
        let body = self.new_block();
        let done = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(idx), Operand::Copy(end)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body, else_bb: done });
        self.switch_to(body);
        let sep = self.new_block();
        let write = self.new_block();
        let nonfirst = self.temp(Ty::Bool);
        self.assign(nonfirst, Rvalue::Binary(BinOp::Gt, Operand::Copy(idx), Operand::Copy(at)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(nonfirst), then_bb: sep, else_bb: write });
        self.switch_to(sep);
        self.append_lit(formatter, ", ");
        self.terminate(Terminator::Goto(write));
        self.switch_to(write);
        let index = Operand::Copy(idx);
        match walk {
            BTreeWalk::Keys | BTreeWalk::SetIter => {
                self.write_btree_walk_column(formatter, &block, &index, Intrinsic::BTreeKeyAt, key_ref)?;
            }
            BTreeWalk::Values | BTreeWalk::ValuesMut | BTreeWalk::IntoValues => {
                self.write_btree_walk_column(formatter, &block, &index, Intrinsic::BTreeValAt, value_ref)?;
            }
            _ => {
                self.append_lit(formatter, "(");
                self.write_btree_walk_column(formatter, &block, &index, Intrinsic::BTreeKeyAt, key_ref)?;
                self.append_lit(formatter, ", ");
                self.write_btree_walk_column(formatter, &block, &index, Intrinsic::BTreeValAt, value_ref)?;
                self.append_lit(formatter, ")");
            }
        }
        let next = self.temp(usize_ty);
        self.assign(next, Rvalue::Binary(BinOp::Add, Operand::Copy(idx), Operand::Int(1, usize_ty)));
        self.assign(idx, Rvalue::Use(Operand::Copy(next)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(done);
        self.append_lit(formatter, "]");
        Ok(())
    }

    /// One column of a walk's entry at `index`, written through its own `Debug`.
    fn write_btree_walk_column(&mut self, formatter: Operand, block: &Operand, index: &Operand, which: Intrinsic, ty: Ty) -> Result<(), ()> {
        let item = self.temp(ty);
        self.assign(item, Rvalue::Call { callee: Callee::Intrinsic(which), args: vec![block.clone(), index.clone()] });
        self.write_debug_payload(formatter, Operand::Copy(item), ty)
    }

    /// One `key: value` of a map's `{:?}`, read at the entry's index.
    fn write_btree_debug_entry(
        &mut self,
        formatter: Operand,
        block: &Operand,
        index: Operand,
        key_ref: Ty,
        value_ref: Ty,
    ) -> Result<(), ()> {
        let key = self.temp(key_ref);
        self.assign(
            key,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeKeyAt), args: vec![block.clone(), index.clone()] },
        );
        self.write_debug_payload(formatter, Operand::Copy(key), key_ref)?;
        self.append_lit(formatter, ": ");
        let value = self.temp(value_ref);
        self.assign(
            value,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeValAt), args: vec![block.clone(), index] },
        );
        self.write_debug_payload(formatter, Operand::Copy(value), value_ref)?;
        Ok(())
    }

    /// The type a reference names, for a printer that must write what is behind
    /// one rather than the address. `None` for a type that is not a reference.
    fn debug_pointee(&self, ty: Ty) -> Option<Ty> {
        match ty {
            Ty::PrimRef { elem, .. } => Some(elem.ty(self.store)),
            Ty::RefTo { pointee, .. } => self.store.pointee_of(pointee),
            Ty::Ref { def, .. } => Some(Ty::Adt(def)),
            _ => None,
        }
    }

    /// A struct's own Debug at a `{:?}` this build lowers itself: rustc's
    /// `Debug::fmt` takes `&self`, so the reference handed in is the argument —
    /// the struct is formatted where it lives rather than through a copy of it.
    fn write_adt_debug(&mut self, formatter: Operand, reference: Operand, def: DefId) -> Result<(), ()> {
        let Some(debug) = self.res.builtins.debug else { return Err(()) };
        let Some((callee, inst)) = self.res.impl_method(Ty::Adt(def), debug, "fmt") else { return Err(()) };
        // The *instantiation* is the def with a body: a derived `Debug` for
        // `Pair<T>` is one generic impl, and the checker minted the one this
        // element names where it asked whether the element prints at all
        // (`Checker::debug_element`). Naming the template here emitted a call to
        // a symbol nobody defines, which is `undefined reference` at link rather
        // than a refusal.
        let callee = self.res.instantiation_in(callee, &inst).unwrap_or(callee);
        let ret = self
            .res
            .trait_of(debug)
            .and_then(|decl| decl.methods.iter().find(|method| method.name == "fmt"))
            .map(|method| method.ret)
            .unwrap_or(Ty::Unit);
        let result = self.temp(ret);
        self.assign(result, Rvalue::Call { callee: Callee::Func(callee), args: vec![reference, formatter] });
        Ok(())
    }

    fn write_debug_payload(&mut self, formatter: Operand, operand: Operand, ty: Ty) -> Result<(), ()> {
        // A payload that is a reference prints the value behind it — rustc's
        // `Debug for &T` forwards to `T`, so `{:?}` of a `Vec<&u8>` is the bytes
        // and `Some(10)` is the number, never an address.
        if let Some(behind) = self.debug_pointee(ty) {
            let read = self.temp(behind);
            self.assign(read, Rvalue::Deref(operand));
            return self.write_debug_payload(formatter, Operand::Copy(read), behind);
        }
        if let Ty::Box(row) = ty {
            if let Some(inner) = self.store.pointee_of(row) {
                let read = self.temp(inner);
                self.assign(read, Rvalue::Deref(operand));
                self.set_flag(read, false);
                return self.write_debug_payload(formatter, Operand::Copy(read), inner);
            }
        }
        match ty {
            Ty::Bool => self.intrinsic(Intrinsic::WriteBool, vec![formatter, operand]),
            Ty::Int(int) => {
                let which = if int.signed() { Intrinsic::WriteInt } else { Intrinsic::WriteUint };
                self.intrinsic(which, vec![formatter, operand]);
            }
            Ty::Float(_) => self.intrinsic(Intrinsic::WriteFloatDebug, vec![formatter, operand]),
            // A `char` payload is the scalar's own quoted form, which rustc's
            // `Debug for char` writes itself: `Some('\'')` in a `{:?}`.
            Ty::Char => self.intrinsic(Intrinsic::WriteCharDebug, vec![formatter, operand]),
            // A pointer payload is the address it is, written by the same word the
            // formatter's `Ptr` leaf writes: `Some(f)` for a `fn(..)` payload is
            // rustc's `Some(0x…)`, and the leaf that prints a bare function
            // pointer has to reach through the container that holds it. There is
            // one address spelling, not a second one per container.
            Ty::FnPtr(_) => self.intrinsic(Intrinsic::WritePtr, vec![formatter, operand]),
            // A raw pointer is the address it is, written by the same word the
            // formatter's `Ptr` leaf writes, so `[0x0]` is `{:?}` of a vector of
            // null pointers exactly as rustc spells it. No arm here meant the
            // payload printer answered `Err` and a program rustc accepts came back
            // `BUSTY001`.
            Ty::RawPtr { .. } => self.intrinsic(Intrinsic::WritePtr, vec![formatter, operand]),
            Ty::Str => self.intrinsic(Intrinsic::WriteStrDebug, vec![formatter, operand]),
            // A payload whose own Debug is a *sequence* — a vector, a slice, an
            // array — prints as the list rustc prints, through the same loop a
            // sequence's own Debug uses. `{:?}` of `Some(vec![1, 2, 3])` had no arm
            // here at all and was `BUSTY001`: the payload printer knew `&[u8]` and
            // nothing else that iterates.
            //
            // The value is read, not owned. A copy of a vector's three words shares
            // the buffer with whoever holds it, so this local is never registered
            // for release — the binding's own drop is the one that frees it.
            Ty::Vec { elem } | Ty::Slice { elem, .. } | Ty::Array { elem, .. } => {
                let held = self.temp(ty);
                self.assign(held, Rvalue::Use(operand));
                self.set_flag(held, false);
                let place = Place { local: held, projections: Vec::new() };
                self.write_slice_debug(formatter, place, elem)?;
            }
            Ty::String => {
                // `operand` is a value: put it in a temp and view it.
                let temp = self.temp(Ty::String);
                self.assign(temp, Rvalue::Use(operand));
                let view = self.temp(Ty::Str);
                self.assign(view, Rvalue::StringView(Place { local: temp, projections: Vec::new() }));
                self.intrinsic(Intrinsic::WriteStrDebug, vec![formatter, Operand::Copy(view)]);
            }
            Ty::Unit => {
                let lit = self.lit_operand("()");
                self.intrinsic(Intrinsic::Append, vec![formatter, lit]);
            }
            // A struct payload by value: its Debug is a `fmt` call that borrows
            // the value, so the operand gets a local and the reference names
            // that. The copy is read-only here — it is never handed to a drop,
            // so a struct that owns heap memory still prints the buffer it
            // shares with the value it came from.
            Ty::Adt(def) => {
                let held = self.temp(ty);
                self.assign(held, Rvalue::Use(operand));
                let reference = self.borrow_adt(Operand::Copy(held), ty)?;
                self.write_adt_debug(formatter, reference, def)?;
            }
            // A nested option as a payload: `Some(Some(7))`, `Some(None)`,
            // `None` — the same tag-and-payload walk the `Option` format part
            // makes, one level in. The value is read, never owned: the copy this
            // takes of it, and of its payload, is not registered for release, so
            // nothing here frees what the option the caller holds still owns.
            Ty::Option { elem } => {
                let held = self.temp(ty);
                self.assign(held, Rvalue::Use(operand));
                self.set_flag(held, false);
                let set = self.temp(Ty::Bool);
                self.assign(set, Rvalue::OptionTag { value: Place::of(held), negated: false });
                let some_bb = self.new_block();
                let none_bb = self.new_block();
                let join = self.new_block();
                self.terminate(Terminator::Switch { cond: Operand::Copy(set), then_bb: some_bb, else_bb: none_bb });
                self.switch_to(some_bb);
                self.append_lit(formatter, "Some(");
                let pretty = self.alternate_here(formatter);
                let enter = self.new_block();
                let body = self.new_block();
                self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: enter, else_bb: body });
                self.switch_to(enter);
                self.pretty_indent(formatter, 1);
                self.pretty_break(formatter);
                self.terminate(Terminator::Goto(body));
                self.switch_to(body);
                let payload_ty = elem.ty(self.store);
                let payload = self.temp(payload_ty);
                self.assign(payload, Rvalue::OptionPayload(Place::of(held)));
                self.set_flag(payload, false);
                self.write_debug_payload(formatter, Operand::Copy(payload), payload_ty)?;
                let close = self.new_block();
                let plain = self.new_block();
                self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: close, else_bb: plain });
                self.switch_to(plain);
                self.append_lit(formatter, ")");
                self.terminate(Terminator::Goto(join));
                self.switch_to(close);
                self.append_lit(formatter, ",");
                self.pretty_indent(formatter, -1);
                self.pretty_break(formatter);
                self.append_lit(formatter, ")");
                self.terminate(Terminator::Goto(join));
                self.switch_to(none_bb);
                self.append_lit(formatter, "None");
                self.terminate(Terminator::Goto(join));
                self.switch_to(join);
            }
            Ty::Tuple(index) => {
                // The members' shapes are joined here, after the two forms part.
                let join_after = self.new_block();
                // A tuple payload's Debug: `(a, b, c)` with each element read
                // out of the value and written by its own shape.
                //
                // **A payload printer borrows; it never copies as an owner.** The
                // reads here are of values the caller already holds and none of
                // the temporaries is registered for release, so nothing on this
                // path is a second owner of what a member holds. An element this
                // shape cannot read without taking ownership is refused by name
                // rather than copied: a copy of an owning value is a second owner,
                // and every statement now releases what it owns.
                let members: Vec<Ty> = self.store.tuple_of(index).map(|row| row.to_vec()).unwrap_or_default();
                // The value is read here, not owned: a copy of a tuple whose
                // members hold buffers shares them with the binding, so this
                // local must never be the one that releases them — the binding's
                // own drop is. The flag says so at the copy's own scope end.
                let held = self.temp(ty);
                self.assign(held, Rvalue::Use(operand));
                self.set_flag(held, false);
                let pretty = self.alternate_here(formatter);
                self.append_lit(formatter, "(");
                // The alternate form is rustc's: one member per indented line and
                // a comma after each, which for a one-tuple is the comma the plain
                // form already writes.
                let enter = self.new_block();
                let members_bb = self.new_block();
                self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: enter, else_bb: members_bb });
                self.switch_to(enter);
                self.pretty_indent(formatter, 1);
                self.pretty_break(formatter);
                self.terminate(Terminator::Goto(members_bb));
                self.switch_to(members_bb);
                for (at, member) in members.iter().enumerate() {
                    if at > 0 {
                        let sep = self.new_block();
                        let plain_sep = self.new_block();
                        let after = self.new_block();
                        self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: sep, else_bb: plain_sep });
                        self.switch_to(plain_sep);
                        self.append_lit(formatter, ", ");
                        self.terminate(Terminator::Goto(after));
                        self.switch_to(sep);
                        self.append_lit(formatter, ",");
                        self.pretty_break(formatter);
                        self.terminate(Terminator::Goto(after));
                        self.switch_to(after);
                    }
                    let element = self.temp(*member);
                    self.assign(element, Rvalue::Read(Place { local: held, projections: vec![Projection::Field(at as u32)] }));
                    self.set_flag(element, false);
                    self.write_debug_payload(formatter, Operand::Copy(element), *member)?;
                }
                let close = self.new_block();
                let plain = self.new_block();
                self.terminate(Terminator::Switch { cond: Operand::Copy(pretty), then_bb: close, else_bb: plain });
                self.switch_to(plain);
                if members.len() == 1 {
                    self.append_lit(formatter, ",");
                }
                self.append_lit(formatter, ")");
                self.terminate(Terminator::Goto(join_after));
                self.switch_to(close);
                if !members.is_empty() {
                    self.append_lit(formatter, ",");
                }
                self.pretty_indent(formatter, -1);
                self.pretty_break(formatter);
                self.append_lit(formatter, ")");
                self.terminate(Terminator::Goto(join_after));
                self.switch_to(join_after);
            }
            _ => return Err(()),
        }
        Ok(())
    }

    fn intrinsic(&mut self, id: Intrinsic, args: Vec<Operand>) {
        let temp = self.temp(Ty::Unit);
        self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(id), args });
    }

    /// The address of a value the formatting call borrows as `&self`: an
    /// intermediate step so `{}` of a type's own value reaches its `fmt`.
    fn borrow_adt(&mut self, operand: Operand, ty: Ty) -> Result<Operand, ()> {
        let reference_ty = match ty {
            Ty::Adt(def) => Ty::Ref { def, mutable: false },
            Ty::Param(index) => Ty::ParamRef { index, mutable: false },
            Ty::Char => Ty::PrimRef { elem: busty_store::ElemTy::Char, mutable: false },
            // A borrowed trait object is handed over as it stands: `Display::fmt`
            // written for `dyn Expected` takes `&dyn Expected`, which is the value
            // this operand already is — the same two words. A `&mut dyn T` is the
            // same two words, and a shared borrow of it is a reborrow of the same
            // address and table.
            Ty::Dyn { row, .. } if !row.owned() => return Ok(operand),
            _ => return Err(()),
        };
        let local = match operand {
            Operand::Copy(local) => local,
            other => {
                let temp = self.temp(ty);
                self.assign(temp, Rvalue::Use(other));
                temp
            }
        };
        let reference = self.temp(reference_ty);
        self.assign(reference, Rvalue::Borrow(Place { local, projections: Vec::new() }));
        Ok(Operand::Copy(reference))
    }

    /// A fresh temporary of the given type.
    fn temp(&mut self, ty: Ty) -> Local {
        self.mir.locals.push(ty);
        Local((self.mir.locals.len() - 1) as u32)
    }

    /// A temporary whose value nothing else names. It is released at the end of
    /// the statement that built it, not where its value was read: the read copies
    /// a field out of it, and the rest of it — the siblings the read did not take,
    /// the allocation a box points at — is still the statement's to release, after
    /// whatever the statement does with the copy.
    fn defer_temp_drop(&mut self, local: Local) {
        self.set_flag(local, true);
        self.temps.push(local);
    }

    /// A temporary built inside a block this statement lowered through, whose
    /// bytes a view the block hands out still names. Releasing it belongs to the
    /// statement the block sits in, not to the inner statement's end.
    fn defer_statement_temp(&mut self, local: Local) {
        self.set_flag(local, true);
        match self.statement_ids.first().copied() {
            Some(id) => self.statement_temps.push((id, local)),
            None => self.temps.push(local),
        }
    }

    /// The end of one statement: its own temporaries newest first, then the
    /// statement-lived ones its nested blocks built.
    fn flush_statement_temps(&mut self, mark: usize, id: u64) {
        self.flush_temps_since(mark);
        let mut held = Vec::new();
        let mut index = 0;
        while index < self.statement_temps.len() {
            if self.statement_temps[index].0 == id {
                held.push(self.statement_temps.remove(index).1);
            } else {
                index += 1;
            }
        }
        for local in held.into_iter().rev() {
            self.drop_local(local);
        }
    }

    /// A field this body took out of a place: the release that reaches the place
    /// later must skip it, and a `bool` that starts false says whether this path
    /// took it. Only a path of plain fields is recorded: a move through a box's
    /// `Deref` leaves the box owning the pointee's storage, and the zeros that
    /// move already writes are what makes the box's glue release nothing there.
    fn note_moved_field(&mut self, place: &Place) {
        if !place.projections.iter().all(|projection| matches!(projection, Projection::Field(_))) {
            return;
        }
        let flag = self.temp(Ty::Bool);
        self.assign(flag, Rvalue::Use(Operand::Bool(true)));
        self.moved_fields.push((place.local, place.projections.clone(), flag));
    }

    /// The end of a statement: every temporary it built and still owns goes,
    /// newest first, and the ones an enclosing statement built stay pending.
    fn flush_temps_since(&mut self, mark: usize) {
        while self.temps.len() > mark {
            let Some(local) = self.temps.pop() else { return };
            self.drop_local(local);
        }
    }

    /// Every pending temporary, newest first: what an exit that leaves the whole
    /// statement releases before the scopes outside it. The list stays — the
    /// paths that do not take the exit reach the statement's end and release
    /// theirs there — and each release is guarded by its own flag, so exactly one
    /// of the two runs it.
    fn exit_temps(&mut self) {
        for index in (0..self.temps.len()).rev() {
            let local = self.temps[index];
            self.drop_local(local);
        }
        for index in (0..self.statement_temps.len()).rev() {
            let local = self.statement_temps[index].1;
            self.drop_local(local);
        }
    }

    fn assign(&mut self, local: Local, value: Rvalue) {
        self.emit(Statement::Assign(local, value));
    }

    /// Lower a block, writing its value into `dest` when it has one. The returned
    /// operand is the block's own value, for a body's tail.
    fn lower_block(&mut self, block: &TBlock, dest: Option<Local>) -> Result<Option<Operand>, ()> {
        self.lower_scoped_block(block, dest, true)
    }

    /// One block. `own_scope` is false for a function's body, whose locals share
    /// the scope its parameters were declared in: rustc drops them first, then the
    /// parameters, in one reverse-declaration walk.
    fn lower_scoped_block(&mut self, block: &TBlock, dest: Option<Local>, own_scope: bool) -> Result<Option<Operand>, ()> {
        if own_scope {
            self.scopes.push(Scope { locals: Vec::new() });
        }
        for stmt in &block.stmts {
            if !self.open {
                // A diverging statement ends its block; the statements after it go
                // into a block of their own, which is what makes `loop { … }`
                // type-check-and-lower rather than fall through.
                let reachable = self.new_block();
                self.switch_to(reachable);
            }
            // A statement's temporaries die where it ends, and the ones an
            // enclosing statement built stay pending across it.
            let temps = self.temps.len();
            let statement_id = self.next_statement_id;
            self.next_statement_id += 1;
            self.statement_ids.push(statement_id);
            match stmt {
                TStmt::Let { local, init } => {
                    match init {
                        Some(init) => {
                            if let Some(from) = self.owner_place(init)? {
                                self.set_flag(from.local, false);
                                self.emit(Statement::MoveVec { from, to: Local(*local) });
                                // The buffer moved: the new binding owns it, and
                                // the old one was emptied so its own drop frees
                                // nothing.
                                self.set_flag(Local(*local), true);
                            } else {
                                // A `let` initialiser is the one place rustc's
                                // temporary-lifetime extension reaches, so this is
                                // where an extended slot's owner is named.
                                let binding_scope = self.scopes.len().saturating_sub(1);
                                let outer = self.extended_into.replace(binding_scope);
                                let value = self.lower_expr(init);
                                self.extended_into = outer;
                                let value = value?;
                                self.assign(Local(*local), Rvalue::Use(value));
                                if releases_on_drop(self.store, init.ty) {
                                    self.set_flag(Local(*local), true);
                                }
                            }
                        }
                        // `let x;`: the slot is declared and holds nothing until an
                        // assignment stores into it. A type that owns something
                        // needs its drop flag written down as empty here, so the
                        // destructor runs only on the paths that assigned it.
                        None => {
                            let ty = self.mir.locals.get(*local as usize).copied();
                            if ty.is_some_and(|ty| releases_on_drop(self.store, ty)) {
                                self.set_flag(Local(*local), false);
                            }
                        }
                    }
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.locals.push(Local(*local));
                    }
                }
                TStmt::LetPat { pattern, init, otherwise } => {
                    // `let _ = …;`: the wildcard binds nothing and moves nothing.
                    // A place-shaped initialiser has no statement to emit at all
                    // (rustc reads nothing there, so the place stays usable), and
                    // any other value is a temporary that dies where the statement
                    // ends, which is what an expression statement does.
                    if matches!(pattern, TPat::Wild) && otherwise.is_none() {
                        // Only a place *read* is side-effect free. `ReadField`
                        // and `DerefRead` carry a base expression that may be a
                        // call, so they are values: they are lowered and dropped
                        // like any other. The predicate is the checker's own, so a
                        // shape that moves flags back there cannot disagree with
                        // the shape that emits no MIR here.
                        let place_shaped = busty_typeck::is_place_read(init);
                        if !place_shaped {
                            // A wildcard is still a `let` statement, so rustc
                            // extends the temporaries its initialiser borrows to
                            // the block as it does for any pattern: `let _ =
                            // &noisy()` releases the value where the block ends.
                            let binding_scope = self.scopes.len().saturating_sub(1);
                            let outer = self.extended_into.replace(binding_scope);
                            let lowered = self.lower_expr(init);
                            self.extended_into = outer;
                            let value = lowered?;
                            // A `Vec` or a `String` owns a buffer rather than
                            // glue, so dropping it is its own statement: rustc
                            // releases `let _ = vec![D];`'s element here, at the
                            // end of the statement, and a bare `Drop` of a buffer
                            // frees nothing at all.
                            if releases_on_drop(self.store, init.ty) {
                                let temp = self.temp(init.ty);
                                self.assign(temp, Rvalue::Use(value));
                                self.defer_temp_drop(temp);
                            }
                        }
                        self.flush_statement_temps(temps, statement_id);
                        self.statement_ids.pop();
                        continue;
                    }
                    // The value is read once and every binding comes out of that
                    // one place, the way a `match` reads its scrutinee.
                    // A pattern that takes no owning value out by value reads the
                    // initialiser's own place: lowering a bare local as a value is
                    // a move, which clears the flag its owner needs to release it —
                    // `let Sink { bytes: ref b, .. } = sink;` borrows the box, and
                    // `sink` still frees it once.
                    let reads_only = matches!(init.kind, TExprKind::Local(_))
                        && !pattern_moves_owned(self.store, &self.mir.locals, pattern);
                    // A pattern that borrows is matched against the place the
                    // initialiser names, for the reason `lower_match` gives: a
                    // `ref mut` into a copy writes the copy, and `let Pair { n:
                    // ref mut v } = w.p;` would leave `w.p.n` at its old value.
                    let read_place = match (&init.kind, pattern_borrows(pattern)) {
                        (TExprKind::Read { place } | TExprKind::Move { place }, true) => Some(self.place(place)),
                        _ => None,
                    };
                    let (scrutinee_local, own_temp) = match (&init.kind, reads_only, &read_place) {
                        (_, _, Some(place)) => (place.local, false),
                        (TExprKind::Local(local), true, _) => (Local(*local), false),
                        // A `let` extends its initialiser's temporaries whether the
                        // pattern under it is a bare binding or not, so the slot an
                        // extended borrow names belongs to the block this statement
                        // is in — not to the innermost scope lowering happens inside.
                        _ => {
                            let binding_scope = self.scopes.len().saturating_sub(1);
                            let outer = self.extended_into.replace(binding_scope);
                            let lowered = self.lower_expr(init);
                            self.extended_into = outer;
                            match lowered? {
                                Operand::Copy(local) => (local, true),
                                value => {
                                    let temp = self.temp(init.ty);
                                    self.assign(temp, Rvalue::Use(value));
                                    (temp, true)
                                }
                            }
                        }
                    };
                    // The same rule `lower_match` states: a `Read` place's temp is
                    // a copy, and the place keeps the owner.
                    let own_temp = own_temp && !matches!(init.kind, TExprKind::Read { .. });
                    let through = scrutinee_derefs(self.store, init.ty, pattern);
                    let place = match &read_place {
                        Some(at) => {
                            let mut at = at.clone();
                            at.projections.extend(through.iter().cloned());
                            at
                        }
                        None => Place { local: scrutinee_local, projections: through.clone() },
                    };
                    let bound_bb = self.new_block();
                    let otherwise_bb = self.new_block();
                    self.lower_pattern(pattern, &place, bound_bb, otherwise_bb)?;
                    // The checker required this block to diverge, so nothing
                    // continues past it and the binding is never read unbound. A
                    // pattern that cannot fail leaves it unreachable, and a block
                    // nothing branches to is not lowered: it is not code.
                    if !busty_typeck::pattern_always(pattern) {
                        if let Some(otherwise) = otherwise {
                            let _ = self.lower_expr(otherwise)?;
                        }
                    }
                    if self.open {
                        self.terminate(Terminator::Unreachable);
                    }
                    self.switch_to(bound_bb);
                    // A pattern that takes no owning value out by value leaves the
                    // whole of it in the temporary this statement built, and the
                    // temporary is the statement's to release: `let Sink { bytes:
                    // ref b, .. } = sink;` borrows the box and still frees it once,
                    // and `bytes: _` frees it without binding it at all.
                    if own_temp && !pattern_moves_owned(self.store, &self.mir.locals, pattern) {
                        self.set_flag(scrutinee_local, true);
                        self.drop_local(scrutinee_local);
                    }
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.locals.extend(busty_typeck::pattern_locals(pattern).into_iter().map(Local));
                    }
                }
                TStmt::Expr(expr) => {
                    let value = self.lower_expr(expr)?;
                    // A value in statement position is a temporary, and a
                    // temporary of a type that owns something is dropped at the
                    // end of its statement: `Box::new(p);` frees the allocation
                    // before the next statement runs, and `vec![D];` releases the
                    // elements it built. A buffer is released by its own
                    // statement and not by glue, so the drop has to go through
                    // the scope's own path rather than a bare `Drop`.
                    //
                    // A place *read* is a copy of words storage still owns, so
                    // it is not this statement's to release: the place, or the
                    // temporary the read came out of, drops them.
                    let place_shaped = matches!(expr.kind, TExprKind::Read { .. } | TExprKind::BoxTake { .. });
                    if releases_on_drop(self.store, expr.ty) && !place_shaped {
                        let temp = self.temp(expr.ty);
                        self.assign(temp, Rvalue::Use(value));
                        self.defer_temp_drop(temp);
                    }
                }
                // A nested item: its definition was hoisted to the module and
                // lowered as that item; the statement emits nothing.
                TStmt::Item => {}
            }
            self.flush_statement_temps(temps, statement_id);
            self.statement_ids.pop();
        }
        let value = match &block.tail {
            None => None,
            Some(tail) => {
                if !self.open {
                    let reachable = self.new_block();
                    self.switch_to(reachable);
                }
                Some(self.lower_expr(tail)?)
            }
        };
        if let (Some(dest), Some(value)) = (dest, value) {
            self.assign(dest, Rvalue::Use(value));
        }
        if own_scope {
            self.drop_scope();
        }
        Ok(value)
    }

    /// The end of a scope: every local it declared that still owns its value is
    /// dropped, newest first.
    fn drop_scope(&mut self) {
        let Some(scope) = self.scopes.pop() else { return };
        for local in scope.locals.into_iter().rev() {
            self.drop_local(local);
        }
    }

    /// The bindings a guard refused, handed back instead of released.
    ///
    /// rustc takes a payload out of the scrutinee in the arm that runs, and no
    /// other: an arm whose guard came out false never owned what it bound. The
    /// binding here holds a copy of a field the scrutinee still has, and the arm
    /// after it reads that same field again. Releasing the copy would free the
    /// buffer the next arm is about to read, and leaving it alone leaves two
    /// owners of one buffer, which the frame's exit then frees twice. So the copy
    /// is emptied without being freed — its words zeroed and its drop flag cleared,
    /// exactly the state a move leaves behind — and the scrutinee keeps the value.
    fn give_back_innermost_scope(&mut self) {
        let locals = self.scopes.last().map(|scope| scope.locals.clone()).unwrap_or_default();
        for local in locals.into_iter().rev() {
            let Some(ty) = self.mir.locals.get(local.0 as usize).copied() else { continue };
            if !releases_on_drop(self.store, ty) {
                continue;
            }
            self.emit(Statement::Inert(Place { local, projections: Vec::new() }));
            self.set_flag(local, false);
        }
    }

    /// The drop flag of one binding, created on first use: a `bool` local that
    /// starts out false, so a value is only dropped after it has been stored.
    fn flag_of(&mut self, local: Local) -> Local {
        if let Some(flag) = self.flags.get(local.0 as usize).copied().flatten() {
            return flag;
        }
        let flag = self.temp(Ty::Bool);
        // A temporary is declared after every binding the checker made, so the
        // table has to grow to hold its flag: a flag nobody recorded is a flag
        // every read of it makes afresh, and a fresh one always says empty.
        if self.flags.len() <= local.0 as usize {
            self.flags.resize(local.0 as usize + 1, None);
        }
        if let Some(slot) = self.flags.get_mut(local.0 as usize) {
            *slot = Some(flag);
        }
        flag
    }

    /// The two words of a trait object, read without moving them, and the
    /// temporary that owns them when the receiver is not a place. A dispatch takes
    /// the receiver by reference, so an object a local owns is still that local's
    /// to drop afterwards — the whole-value read a bare `Local` normally is would
    /// clear its drop flag and leak the allocation. An object the expression built
    /// (`make().show()`) is named by nothing else, so it is that temporary's
    /// allocation and the caller releases it after the call; a `&dyn` receiver is a
    /// borrow and owns nothing.
    fn lower_dyn_receiver(&mut self, expr: &TExpr) -> Result<(Operand, Option<Local>), ()> {
        match expr.kind {
            TExprKind::Local(local) => Ok((Operand::Copy(Local(local)), None)),
            // A receiver that names an object — `(*p).get()` through a `&dyn T`,
            // a `*const dyn T` or a `Box<dyn T>`, `s.p.get()` on a field holding
            // one, and the `&&dyn T` a `for` binding over a sequence gives — is
            // not a word to read: the two words the dispatch is handed are the
            // *pointer's*, and a read at the data address takes the object's
            // first word for the pair, so the call lands on whatever the value's
            // first word says.
            TExprKind::Read { .. } if matches!(expr.ty, Ty::DynPointee { .. }) || is_object_pair(expr.ty) => {
                self.lower_object_pair(expr)
            }
            TExprKind::Deref(_) if matches!(expr.ty, Ty::DynPointee { .. }) => self.lower_object_pair(expr),
            // A field read or a capture is a place the value already lives in: the
            // value is copied out of it without moving, so the owner behind the
            // place drops it and the dispatch here must not.
            TExprKind::Read { .. } => Ok((self.lower_expr(expr)?, None)),
            // A receiver the checker walked through the boxes that hold its object
            // (`Box<Box<dyn T>>`, whose pair sits a word deeper): each step is a
            // read of the pointee, and what sits at the bottom of the chain owns
            // the boxes. A value this statement made is copied into a temporary of
            // its own and released when the statement ends — after the dispatch,
            // as an owned object handed to the call would be — while a place's
            // words belong to whoever owns the place, so the reads copy them and
            // nothing here frees them.
            TExprKind::DerefRead { .. } => {
                let mut nodes: Vec<&TExpr> = Vec::new();
                let mut node = expr;
                while let TExprKind::DerefRead { base } = &node.kind {
                    nodes.push(node);
                    node = base;
                }
                nodes.reverse();
                let mut value = self.lower_expr(node)?;
                let mut owned = None;
                let holds_nothing = matches!(node.kind, TExprKind::Local(_) | TExprKind::Read { .. } | TExprKind::Borrow { .. });
                if !holds_nothing && owns_something(self.store, node.ty) {
                    let temp = self.temp(node.ty);
                    self.assign(temp, Rvalue::Use(value));
                    value = Operand::Copy(temp);
                    owned = Some(temp);
                }
                let mut current = node.ty;
                for step in nodes {
                    // A dereference of a trait object's pair is that pair: the
                    // object `(*q)` names is the two words `q` holds, and a read
                    // at the data address would take the object's first word for
                    // the pair — a vtable read out of the value, called through.
                    if is_object_pair(step.ty) && is_object_pair(current) {
                        current = step.ty;
                        continue;
                    }
                    let temp = self.temp(step.ty);
                    self.assign(temp, Rvalue::Deref(value));
                    value = Operand::Copy(temp);
                    current = step.ty;
                }
                Ok((value, owned))
            }
            _ => {
                let value = self.lower_expr(expr)?;
                if !matches!(expr.ty, Ty::Dyn { row, .. } if row.owned()) {
                    return Ok((value, None));
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Use(value));
                Ok((Operand::Copy(temp), Some(temp)))
            }
        }
    }

    /// The cursor one vector binding's releases advance, made on first use. One
    /// word per binding, because a release of that binding can be interrupted by a
    /// panicking destructor and the frame's unwind entry has to find the same word
    /// the interrupted loop was holding.
    fn release_cursor(&mut self, local: Local) -> Local {
        if let Some((_, cursor)) = self.release_cursors.iter().find(|(vector, _)| *vector == local) {
            return *cursor;
        }
        let cursor = self.temp(Ty::Int(IntTy::Usize));
        self.release_cursors.push((local, cursor));
        cursor
    }

    /// `v.retain(f)`: a walk over the live elements in order, the predicate asked
    /// about a borrowed element, the kept ones closing up behind it and the rest
    /// released where they stand.
    ///
    /// The count the loop compares against is read once, before the walk, and the
    /// vector's length becomes `kept` at the top of every turn: a destructor that
    /// panics then leaves a vector that describes the survivors alone, so the
    /// frame's release frees no duplicate. The elements the walk never reached leak
    /// in that case, which is the trade rustc's own `BackshiftOnDrop` makes by
    /// finishing the shift instead.
    ///
    /// The element is borrowed unchecked — `get_unchecked`'s address without its
    /// name — because the length is deliberately *not* the live count while the
    /// walk runs; the loop's own bound is what makes the index in bounds.
    /// `v.split_off(at)`: a fresh vector filled with the receiver's elements from
    /// `at` on, one `remove(at)` and one `push` a turn — the element leaves the
    /// receiver exactly where it lands in the answer, so nothing is copied and
    /// nothing is freed twice.
    ///
    /// rustc panics when `at` is past the length, and so does this: the guard is
    /// the one `Option::unwrap` writes, with rustc's own sentence.
    fn lower_vec_split_off(&mut self, base: &TPlace, at: &TExpr, elem: ElemTy, span: busty_span::Span) -> Result<Operand, ()> {
        let place = self.place(base);
        let at_value = self.lower_expr(at)?;
        let split_at = self.temp(Ty::Int(IntTy::Usize));
        self.assign(split_at, Rvalue::Use(at_value));
        let usize_ty = Ty::Int(IntTy::Usize);
        let total = self.temp(usize_ty);
        self.assign(total, Rvalue::Len(place.clone()));
        let over = self.temp(Ty::Bool);
        self.assign(over, Rvalue::Binary(BinOp::Gt, Operand::Copy(split_at), Operand::Copy(total)));
        let inside = self.new_block();
        let outside = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(over), then_bb: outside, else_bb: inside });
        self.switch_to(outside);
        let index = self.mir.literals.len() as u32;
        self.mir.literals.push(Literal::text("cannot split off at a nonexistent index"));
        let gone = self.temp(Ty::Unit);
        self.assign(gone, Rvalue::Call { callee: Callee::Panic(index), args: Vec::new() });
        // The frame names the call the way `remove`'s does — the receiver's own
        // span, which is where this build's panics for a method call point.
        self.panics_at(span);
        self.terminate(Terminator::Unreachable);
        self.switch_to(inside);
        let answer = self.temp(Ty::Vec { elem });
        self.assign(answer, Rvalue::VecNew { elem });
        let head = self.new_block();
        let body = self.new_block();
        let done = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let len = self.temp(usize_ty);
        self.assign(len, Rvalue::Len(place.clone()));
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(split_at), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body, else_bb: done });
        self.switch_to(body);
        let moved = self.temp(elem.ty(self.store));
        self.assign(moved, Rvalue::Remove { base: place.clone(), index: Operand::Copy(split_at), elem });
        self.emit(Statement::Push { base: Place { local: answer, projections: Vec::new() }, value: Operand::Copy(moved) });
        self.terminate(Terminator::Goto(head));
        self.switch_to(done);
        Ok(Operand::Copy(answer))
    }

    /// `v.reverse()`: from both ends towards the middle, one exchange a turn.
    fn lower_vec_reverse(&mut self, base: &TPlace) -> Result<Operand, ()> {
        let place = self.place(base);
        let usize_ty = Ty::Int(IntTy::Usize);
        let total = self.temp(usize_ty);
        self.assign(total, Rvalue::Len(place.clone()));
        let half = self.temp(usize_ty);
        self.assign(half, Rvalue::Binary(BinOp::Div, Operand::Copy(total), Operand::Int(2, usize_ty)));
        let at = self.temp(usize_ty);
        self.assign(at, Rvalue::Use(Operand::Int(0, usize_ty)));
        let head = self.new_block();
        let body = self.new_block();
        let done = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(at), Operand::Copy(half)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body, else_bb: done });
        self.switch_to(body);
        let mirrored = self.temp(usize_ty);
        self.assign(mirrored, Rvalue::Binary(BinOp::Sub, Operand::Copy(total), Operand::Copy(at)));
        let last = self.temp(usize_ty);
        self.assign(last, Rvalue::Binary(BinOp::Sub, Operand::Copy(mirrored), Operand::Int(1, usize_ty)));
        self.emit(Statement::Swap { base: place, i: Operand::Copy(at), j: Operand::Copy(last) });
        let step = self.temp(usize_ty);
        self.assign(step, Rvalue::Binary(BinOp::Add, Operand::Copy(at), Operand::Int(1, usize_ty)));
        self.assign(at, Rvalue::Use(Operand::Copy(step)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(done);
        let unit = self.temp(Ty::Unit);
        self.assign(unit, Rvalue::Use(Operand::Unit));
        Ok(Operand::Copy(unit))
    }

    /// `v.swap_remove(i)`: the last element into `i`, then that slot taken out —
    /// `swap(i, len-1)` followed by `remove(len-1)`, so the element the caller gets
    /// back is the one that was at `i` and nothing is shifted.
    ///
    /// `swap` is the bounds-checked exchange (so an `i` at or past the length panics
    /// as rustc's does), and `remove` of the last index is the take-and-shrink the
    /// vector already has, which moves the element into the caller's binding and
    /// releases nothing it should keep.
    fn lower_vec_swap_remove(&mut self, base: &TPlace, index: &TExpr, elem: ElemTy) -> Result<Operand, ()> {
        let place = self.place(base);
        let index = self.lower_expr(index)?;
        let usize_ty = Ty::Int(IntTy::Usize);
        let total = self.temp(usize_ty);
        self.assign(total, Rvalue::Len(place.clone()));
        let last = self.temp(usize_ty);
        self.assign(last, Rvalue::Binary(BinOp::Sub, Operand::Copy(total), Operand::Int(1, usize_ty)));
        self.emit(Statement::Swap { base: place.clone(), i: index, j: Operand::Copy(last) });
        let taken = self.temp(elem.ty(self.store));
        self.assign(taken, Rvalue::Remove { base: place, index: Operand::Copy(last), elem });
        Ok(Operand::Copy(taken))
    }

    /// `v.contains(&x)`: one walk from the first element, stopped at the first
    /// equal one — rustc's own loop, which is why the answer for an element that is
    /// its own bytes and one whose `PartialEq` is written by the crate are the same
    /// walk with a different comparison in it.
    ///
    /// The comparison is [`ElemEq`]: the runtime's `busty_elem_eq` for an element
    /// whose value is its bytes, or the element type's own `eq` for one this crate
    /// declares. `through` is the element that is itself a reference: the two
    /// operands are then compared at what they point at, which is rustc's
    /// `PartialEq for &T` delegating to the pointee's.
    fn lower_vec_contains(
        &mut self,
        base: &TPlace,
        needle: &TExpr,
        elem: ElemTy,
        eq: &ElemEq,
        through: bool,
    ) -> Result<Operand, ()> {
        let place = self.place(base);
        let needle = self.lower_expr(needle)?;
        let usize_ty = Ty::Int(IntTy::Usize);
        let total = self.temp(usize_ty);
        self.assign(total, Rvalue::Len(place.clone()));
        let at = self.temp(usize_ty);
        self.assign(at, Rvalue::Use(Operand::Int(0, usize_ty)));
        let found = self.temp(Ty::Bool);
        self.assign(found, Rvalue::Use(Operand::Bool(false)));
        let head = self.new_block();
        let body = self.new_block();
        let hit = self.new_block();
        let next = self.new_block();
        let done = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(at), Operand::Copy(total)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body, else_bb: done });
        self.switch_to(body);
        let slot_ty = match elem {
            ElemTy::Adt(def) => Ty::Ref { def, mutable: false },
            other => Ty::PrimRef { elem: other, mutable: false },
        };
        let slot = self.temp(slot_ty);
        self.assign(slot, Rvalue::ElementGet { base: place, index: Operand::Copy(at), checked: false });
        // An element that is itself a reference is compared at what it points at:
        // the walk reads the address out of the slot, and the needle — the `&&T`
        // the caller wrote — is read the same way, so both operands are the `&T`
        // the element's own `eq` takes.
        let (left, right) = if through {
            let pointee_ty = elem.ty(self.store);
            let left = self.temp(pointee_ty);
            self.assign(left, Rvalue::Deref(Operand::Copy(slot)));
            let right = self.temp(pointee_ty);
            self.assign(right, Rvalue::Deref(needle));
            (Operand::Copy(left), Operand::Copy(right))
        } else {
            (Operand::Copy(slot), needle)
        };
        let equal = self.temp(Ty::Bool);
        match eq {
            ElemEq::Bytes { kind, stride } => {
                self.assign(equal, Rvalue::ElemEq { left, right, stride: *stride, kind: *kind });
            }
            ElemEq::Call { callee, .. } => {
                self.assign(equal, Rvalue::Call { callee: Callee::Func(*callee), args: vec![left, right] });
            }
        }
        self.terminate(Terminator::Switch { cond: Operand::Copy(equal), then_bb: hit, else_bb: next });
        self.switch_to(hit);
        self.assign(found, Rvalue::Use(Operand::Bool(true)));
        self.terminate(Terminator::Goto(done));
        self.switch_to(next);
        let step = self.temp(usize_ty);
        self.assign(step, Rvalue::Binary(BinOp::Add, Operand::Copy(at), Operand::Int(1, usize_ty)));
        self.assign(at, Rvalue::Use(Operand::Copy(step)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(done);
        Ok(Operand::Copy(found))
    }

    fn lower_vec_retain(&mut self, base: &TPlace, predicate: &TExpr, elem: ElemTy, mutable: bool) -> Result<Operand, ()> {
        let place = self.place(base);
        let callee = self.lower_expr(predicate)?;
        let callee_ty = predicate.ty;
        let callee = match callee_ty {
            Ty::FnItem(def) => Callee::Func(def),
            Ty::FnPtr(_) => Callee::Ptr(callee),
            Ty::Closure(_) => Callee::Closure(callee),
            _ => return Err(()),
        };
        let usize_ty = Ty::Int(IntTy::Usize);
        let total = self.temp(usize_ty);
        self.assign(total, Rvalue::Len(place.clone()));
        let kept = self.temp(usize_ty);
        let at = self.temp(usize_ty);
        let zero = Operand::Int(0, usize_ty);
        self.assign(kept, Rvalue::Use(zero.clone()));
        self.assign(at, Rvalue::Use(zero));
        let head = self.new_block();
        let body = self.new_block();
        let done = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(at), Operand::Copy(total)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body, else_bb: done });
        self.switch_to(body);
        self.emit(Statement::SetVecLen { base: place.clone(), value: Operand::Copy(kept) });
        let seen = match elem {
            ElemTy::Adt(def) => Ty::Ref { def, mutable },
            other => Ty::PrimRef { elem: other, mutable },
        };
        let borrowed = self.temp(seen);
        self.assign(borrowed, Rvalue::ElementGet { base: place.clone(), index: Operand::Copy(at), checked: false });
        let keeps = self.temp(Ty::Bool);
        self.assign(keeps, Rvalue::Call { callee, args: vec![Operand::Copy(borrowed)] });
        let keep_bb = self.new_block();
        let drop_bb = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(keeps), then_bb: keep_bb, else_bb: drop_bb });
        self.switch_to(keep_bb);
        // A kept element is moved down only when the walk has released something:
        // `kept` and `at` are equal exactly while nothing has been.
        let apart = self.temp(Ty::Bool);
        self.assign(apart, Rvalue::Binary(BinOp::Ne, Operand::Copy(kept), Operand::Copy(at)));
        let move_bb = self.new_block();
        let counted = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(apart), then_bb: move_bb, else_bb: counted });
        self.switch_to(move_bb);
        self.emit(Statement::ElementMove {
            base: place.clone(),
            from: Operand::Copy(at),
            to: Operand::Copy(kept),
            elem,
        });
        self.terminate(Terminator::Goto(counted));
        self.switch_to(counted);
        let next = self.temp(usize_ty);
        self.assign(next, Rvalue::Binary(BinOp::Add, Operand::Copy(kept), Operand::Int(1, usize_ty)));
        self.assign(kept, Rvalue::Use(Operand::Copy(next)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(drop_bb);
        self.emit(Statement::ElementDrop { base: place.clone(), index: Operand::Copy(at), elem });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        let stepped = self.temp(usize_ty);
        self.assign(stepped, Rvalue::Binary(BinOp::Add, Operand::Copy(at), Operand::Int(1, usize_ty)));
        self.assign(at, Rvalue::Use(Operand::Copy(stepped)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(done);
        self.emit(Statement::SetVecLen { base: place, value: Operand::Copy(kept) });
        Ok(Operand::Unit)
    }

    /// `v.drain(..)`: the whole live run of elements moved into a vector of its
    /// own, and the receiver left empty with its buffer intact — the capacity
    /// rustc's own `drain` keeps, which a later `push` reuses.
    ///
    /// The destination's capacity is taken from the length before any of the run
    /// moves, so the transfer inside the statement needs no growth and can be one
    /// copy of the run; what makes it a move is the source's length going to zero,
    /// which is the only thing that says an element is anyone's. No destructor runs
    /// between the two, so a panic cannot leave an element owned by both.
    fn lower_vec_drain(&mut self, base: &TPlace, elem: ElemTy) -> Result<Operand, ()> {
        let place = self.place(base);
        let count = self.temp(Ty::Int(IntTy::Usize));
        self.assign(count, Rvalue::Len(place.clone()));
        let dest = self.temp(Ty::Vec { elem });
        self.assign(dest, Rvalue::VecWithCapacity { elem, cap: Operand::Copy(count) });
        self.emit(Statement::VecDrain { base: place, dest: Place { local: dest, projections: Vec::new() }, elem });
        Ok(Operand::Copy(dest))
    }

    /// `v.join(sep)` over elements whose text is reached through `Borrow<str>`:
    /// the loop the crate would write, one element per turn.
    ///
    /// The elements cannot be read where they sit the way a `&str` or a `String`
    /// can — `clap_builder`'s `Vec<Id>` holds a newtype whose own words are not
    /// text — so each turn calls the `borrow` this crate's impl answers and appends
    /// the `&str` it returns, with the separator before every element but the
    /// first. The answer is one `String` built by the pushes, which owns its buffer
    /// and holds nothing the sequence holds. The separator is lowered before the
    /// loop, so it is evaluated whether or not the sequence has an element, exactly
    /// as an argument is in rustc.
    fn lower_str_join_by(&mut self, base: &TPlace, sep: &TExpr, elem: ElemTy, borrow: busty_store::DefId) -> Result<Operand, ()> {
        let place = self.place(base);
        let sep = self.lower_expr(sep)?;
        let seen = match elem {
            ElemTy::Adt(def) => Ty::Ref { def, mutable: false },
            other => Ty::PrimRef { elem: other, mutable: false },
        };
        let usize_ty = Ty::Int(IntTy::Usize);
        let out = self.temp(Ty::String);
        self.assign(out, Rvalue::StringNew);
        let total = self.temp(usize_ty);
        self.assign(total, Rvalue::Len(place.clone()));
        let at = self.temp(usize_ty);
        let zero = Operand::Int(0, usize_ty);
        self.assign(at, Rvalue::Use(zero.clone()));
        let head = self.new_block();
        let body = self.new_block();
        let done = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(at), Operand::Copy(total)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body, else_bb: done });
        self.switch_to(body);
        // The separator sits between elements and nowhere else: before every turn
        // after the first.
        let later = self.temp(Ty::Bool);
        self.assign(later, Rvalue::Binary(BinOp::Ne, Operand::Copy(at), zero));
        let sep_bb = self.new_block();
        let elem_bb = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(later), then_bb: sep_bb, else_bb: elem_bb });
        self.switch_to(sep_bb);
        let pushed = self.temp(Ty::Unit);
        self.assign(pushed, Rvalue::StrPush { base: Place { local: out, projections: Vec::new() }, value: sep });
        self.terminate(Terminator::Goto(elem_bb));
        self.switch_to(elem_bb);
        let borrowed = self.temp(seen);
        self.assign(borrowed, Rvalue::ElementGet { base: place.clone(), index: Operand::Copy(at), checked: false });
        let view = self.temp(Ty::Str);
        self.assign(view, Rvalue::Call { callee: Callee::Func(borrow), args: vec![Operand::Copy(borrowed)] });
        let appended = self.temp(Ty::Unit);
        self.assign(appended, Rvalue::StrPush { base: Place { local: out, projections: Vec::new() }, value: Operand::Copy(view) });
        let next = self.temp(usize_ty);
        self.assign(next, Rvalue::Binary(BinOp::Add, Operand::Copy(at), Operand::Int(1, usize_ty)));
        self.assign(at, Rvalue::Use(Operand::Copy(next)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(done);
        Ok(Operand::Copy(out))
    }

    /// Point a vector's cursor at the first element its release still owns: 0 for
    /// the whole live length, and the count a by-value `for` had taken when the
    /// release is only its untouched tail.
    fn release_from(&mut self, place: &Place, start: Option<Local>) -> Local {
        let cursor = self.release_cursor(place.local);
        let value = match start {
            Some(start) => Operand::Copy(start),
            None => Operand::Int(0, Ty::Int(IntTy::Usize)),
        };
        self.assign(cursor, Rvalue::Use(value));
        cursor
    }

    /// Set a binding's flag: true when it holds a value, false when it gave one
    /// away.
    fn set_flag(&mut self, local: Local, held: bool) {
        let flag = self.flag_of(local);
        self.assign(flag, Rvalue::Use(Operand::Bool(held)));
    }

    /// Drop a place only when its flag says it still holds something: the runtime
    /// form of "the value may have moved on a path that reached here".
    fn drop_if_held(&mut self, place: Place, flag: Local) {
        if !self.open {
            return;
        }
        let drop_bb = self.new_block();
        let join_bb = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(flag), then_bb: drop_bb, else_bb: join_bb });
        self.switch_to(drop_bb);
        // A buffer goes back to the allocator through the runtime's own free; a
        // value with glue goes through the glue.
        let buffer = matches!(
            self.mir.locals.get(place.local.0 as usize).copied(),
            Some(ty) if owns_buffer(ty) && place.projections.is_empty()
        );
        // The flag is cleared before the glue runs, not after it: the value is gone
        // from the binding from the moment its `Drop::drop` is entered, so a panic
        // inside that glue unwinds past a flag that already says so instead of
        // releasing the same value a second time.
        //
        // A buffer is the exception, and for the same reason read the other way: its
        // release is a loop over the live elements, so an interrupted one has
        // elements still its own, and the frame's unwind walk has to finish the job
        // from the release's cursor. The flag therefore stays set until the loop has
        // run to the end — a later release of a finished one finds its words zeroed
        // and its cursor at the length.
        if !buffer {
            self.assign(flag, Rvalue::Use(Operand::Bool(false)));
        }
        if buffer {
            let from = self.release_from(&place, None);
            self.emit(Statement::DropVec { base: place, from });
            self.assign(flag, Rvalue::Use(Operand::Bool(false)));
        } else {
            self.emit(Statement::Drop(place));
        }
        self.terminate(Terminator::Goto(join_bb));
        self.switch_to(join_bb);
    }

    /// Drop one local's value unless its flag says it moved out, and unless its
    /// type owns nothing. Codegen turns a `Drop` of a type with no glue into
    /// nothing, so the statement only needs the coarse test.
    fn drop_local(&mut self, local: Local) {
        let Some(ty) = self.mir.locals.get(local.0 as usize).copied() else { return };
        // An `Option` owns whatever its payload owns, and its payload is only
        // there for the tag that says so: the drop is the payload's, taken out
        // from behind the tag rather than the option's own (it has no glue).
        if let Ty::Option { elem } = ty {
            let payload = elem.ty(self.store);
            if !owns_something(self.store, payload) && !owns_buffer(payload) {
                return;
            }
            let flag = self.flag_of(local);
            self.drop_option_if_held(local, elem, flag);
            return;
        }
        let parameter = (local.0 as usize) < self.mir.params as usize;
        let open_may_own = matches!(ty, Ty::Assoc(_)) || (matches!(ty, Ty::Param(_)) && !parameter);
        if !owns_something(self.store, ty) && !owns_buffer(ty) && !open_may_own {
            return;
        }
        let flag = self.flag_of(local);
        let moved: Vec<(Vec<Projection>, Local)> = self
            .moved_fields
            .iter()
            .filter(|(at, _, _)| *at == local)
            .map(|(_, path, flag)| (path.clone(), *flag))
            .collect();
        if moved.is_empty() {
            self.drop_if_held(Place { local, projections: Vec::new() }, flag);
        } else {
            // A parent a move took a field out of: what is left is released field
            // by field, and the fields a move took are skipped on the paths that
            // took them.
            self.drop_parts_if_held(Place { local, projections: Vec::new() }, ty, flag, &moved);
        }
    }

    /// A partially moved value's release: the parent's own flag decides whether it
    /// holds anything, and each field is released at its own place rather than
    /// through the parent's glue, which would run the destructor of a field whose
    /// value now belongs to whoever took it.
    fn drop_parts_if_held(&mut self, place: Place, ty: Ty, flag: Local, moved: &[(Vec<Projection>, Local)]) {
        if !self.open {
            return;
        }
        let drop_bb = self.new_block();
        let join_bb = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(flag), then_bb: drop_bb, else_bb: join_bb });
        self.switch_to(drop_bb);
        self.assign(flag, Rvalue::Use(Operand::Bool(false)));
        self.release_fields(place, ty, moved);
        self.terminate(Terminator::Goto(join_bb));
        self.switch_to(join_bb);
    }

    /// One place's release with the fields a move took left out of it. `moved`
    /// carries the paths that left this place, relative to it; a place whose own
    /// path is one of them is released only where that move's flag says it did not
    /// happen, and a place with a moved field inside is walked down to that field.
    fn release_fields(&mut self, place: Place, ty: Ty, moved: &[(Vec<Projection>, Local)]) {
        if !self.open {
            return;
        }
        if moved.is_empty() {
            self.emit(Statement::Drop(place));
            return;
        }
        // One flag per move site, and a path can be moved from more than one site —
        // `if c { let a = h.f; } else { let b = h.f; }` takes the field on both
        // paths — so every flag that names this path has to say "not taken" before
        // the field is released here.
        let flags: Vec<Local> = moved
            .iter()
            .filter(|(path, _)| path.is_empty())
            .map(|(_, flag)| *flag)
            .collect();
        if !flags.is_empty() {
            let mut guards = Vec::with_capacity(flags.len());
            for flag in &flags {
                let drop_bb = self.new_block();
                let join_bb = self.new_block();
                self.terminate(Terminator::Switch {
                    cond: Operand::Copy(*flag),
                    then_bb: join_bb,
                    else_bb: drop_bb,
                });
                self.switch_to(drop_bb);
                guards.push(join_bb);
            }
            self.emit(Statement::Drop(place));
            for join_bb in guards.into_iter().rev() {
                self.terminate(Terminator::Goto(join_bb));
                self.switch_to(join_bb);
            }
            return;
        }
        // Every moved path below this place starts with a field of it, so the
        // fields are the units: the ones nothing left are released whole.
        let fields: Option<Vec<Ty>> = match ty {
            Ty::Adt(def) => self
                .res
                .layout(def)
                .filter(|layout| !layout.has_tag && !layout.union)
                .and_then(|layout| layout.variants.first().map(|variant| variant.fields.clone())),
            Ty::Tuple(row) => self.store.tuple_of(row).map(<[Ty]>::to_vec),
            _ => None,
        };
        let Some(fields) = fields else {
            // A place no field walk reaches: nothing it holds was recorded, and
            // releasing the whole of it is what every other path already does.
            self.emit(Statement::Drop(place));
            return;
        };
        for (index, field) in fields.into_iter().enumerate() {
            let inside: Vec<(Vec<Projection>, Local)> = moved
                .iter()
                .filter_map(|(path, flag)| match path.split_first() {
                    Some((Projection::Field(slot), rest)) if *slot == index as u32 => {
                        Some((rest.to_vec(), *flag))
                    }
                    _ => None,
                })
                .collect();
            let mut at = place.clone();
            at.projections.push(Projection::Field(index as u32));
            self.release_fields(at, field, &inside);
        }
    }

    /// Drop an `Option` binding's payload when its tag says there is one, and
    /// only when the binding's flag says it still holds the option: the payload
    /// is the value that owns something, and an option's own layout has no glue
    /// to release it.
    fn drop_option_if_held(&mut self, local: Local, elem: ElemTy, flag: Local) {
        if !self.open {
            return;
        }
        let payload_ty = elem.ty(self.store);
        let some_bb = self.new_block();
        let join_bb = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(flag), then_bb: some_bb, else_bb: join_bb });
        self.switch_to(some_bb);
        let held = self.temp(Ty::Bool);
        self.assign(held, Rvalue::OptionTag { value: Place::of(local), negated: false });
        let drop_bb = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(held), then_bb: drop_bb, else_bb: join_bb });
        self.switch_to(drop_bb);
        let payload = self.temp(payload_ty);
        self.assign(payload, Rvalue::OptionPayload(Place::of(local)));
        // The option is given up from the moment its payload's release starts, so a
        // panic inside that release unwinds past a flag that already says so. The
        // payload has its own drop plan — the copy this reads carries the same
        // pointer, and the release that panics is resumed from there, not re-entered
        // by the frame's entry for the option.
        self.assign(flag, Rvalue::Use(Operand::Bool(false)));
        self.drop_value(payload, payload_ty);
        self.terminate(Terminator::Goto(join_bb));
        self.switch_to(join_bb);
    }

    /// What an early exit leaves behind: every scope opened inside the loop (for
    /// a `break`/`continue`) or the whole function (for a `return`). The scopes
    /// stay on the stack — the blocks lexically inside them keep lowering — and
    /// their drops are emitted here, at the exit.
    fn drop_down_to(&mut self, depth: usize) {
        for index in (depth..self.scopes.len()).rev() {
            let Some(scope) = self.scopes.get(index) else { continue };
            let locals = scope.locals.clone();
            for local in locals.into_iter().rev() {
                self.drop_local(local);
            }
        }
    }

    /// One checked place as a MIR place.
    fn place(&self, place: &TPlace) -> Place {
        Place {
            local: Local(place.local),
            projections: place
                .projections
                .iter()
                .map(|projection| match projection {
                    TProjection::Deref => Projection::Deref,
                    TProjection::Field(index) => Projection::Field(*index),
                })
                .collect(),
        }
    }

    /// The local a receiver is borrowed from: the place the receiver expression
    /// names, or a temporary holding its value. A `&mut self` method that writes
    /// through its receiver must be given the *place*, not a copy of it.
    /// A receiver as a place. The second value is a temporary this call owns
    /// when the receiver was not a place at all: `N { .. }.get()` materialises the
    /// value, and its glue belongs to the statement, not to the callee that only
    /// borrowed it.
    /// Whether an expression names storage rather than a value this statement
    /// built, which is what decides whether a use of it has to release it.
    fn is_place_expr(&self, expr: &TExpr) -> bool {
        matches!(expr.kind, TExprKind::Local(_) | TExprKind::Read { .. })
    }

    /// The pair an unsized object receiver names: the place the dereference
    /// reads is one dereference out — the pointer's own two words — or the value
    /// the dereference names, for `*expr` over a value.
    fn lower_object_pair(&mut self, expr: &TExpr) -> Result<(Operand, Option<Local>), ()> {
        let pair = match expr.ty {
            Ty::DynPointee { def, row } => Ty::Dyn { def, row },
            other => other,
        };
        let temp = self.temp(pair);
        match &expr.kind {
            TExprKind::Read { place } => {
                let mut place = self.place(place);
                // The dereference is virtual — the object is the pointer's own
                // two words — exactly when what the dereference names *is* the
                // pair: a `&dyn T`, a `*const dyn T`, a `Box<dyn T>`. When it
                // names a slot holding one (`step: &&dyn T`, whose `(*step)` is
                // the pair at that address) the dereference is a read of sixteen
                // bytes and stays.
                let virtual_deref = matches!(place.projections.last(), Some(Projection::Deref))
                    && self.word_before_last_is_the_pair(&place);
                if virtual_deref {
                    place.projections.pop();
                }
                self.assign(temp, Rvalue::Read(place));
            }
            // `*expr` over a value: the pair is the value itself when that value
            // is one (`&dyn T`, `*const dyn T`), and when it is not — a
            // `Box<dyn T>` is one word whose object lives behind it — the
            // dereference stays the dereference it always was.
            TExprKind::Deref(base) if is_object_pair(base.ty) => {
                let value = self.lower_expr(base)?;
                self.assign(temp, Rvalue::Use(value));
            }
            _ => return self.lower_expr(expr).map(|value| (value, None)),
        }
        Ok((Operand::Copy(temp), None))
    }

    /// Whether the place a projection list names, one projection short of its
    /// last `Deref`, is where the object's two words actually sit: the pair
    /// itself (`Ty::Dyn`, `*const dyn T`) rather than a pointer to a slot that
    /// holds one. `false` for a walk this cannot read — an indexed or
    /// generic-instantiated field — so the dereference stays a read, which is
    /// what every one of them was before the pair existed.
    fn word_before_last_is_the_pair(&self, place: &Place) -> bool {
        let Some((_, prefix)) = place.projections.split_last() else { return false };
        let Some(mut ty) = self.mir.locals.get(place.local.0 as usize).copied() else { return false };
        for projection in prefix {
            match projection {
                Projection::Deref => {
                    ty = match ty {
                        Ty::Dyn { def, row, .. } => Ty::DynPointee { def, row },
                        Ty::RefTo { pointee, .. } | Ty::Ptr(pointee) => match self.store.pointee_of(pointee) {
                            Some(inner) => inner,
                            None => return false,
                        },
                        _ => return false,
                    }
                }
                Projection::Field(index) => {
                    let Ty::Adt(def) = ty else { return false };
                    let Some(adt) = self.res.adt(def) else { return false };
                    let Some(field) = adt.variants.first().and_then(|variant| variant.fields.get(*index as usize)) else {
                        return false;
                    };
                    ty = field.ty;
                }
            }
        }
        is_object_pair(ty)
    }

    fn receiver_place(&mut self, expr: &TExpr) -> Result<(Place, Option<Local>), ()> {
        match &expr.kind {
            TExprKind::Local(local) => Ok((Place { local: Local(*local), projections: Vec::new() }, None)),
            TExprKind::Read { place } => Ok((self.place(place), None)),
            // An indexed element (`buf[i].write(v)`): the element's address is
            // the borrow — `ElementRef` computes it bounds-checked, and the
            // place is that address dereferenced, so an autoref borrows the
            // element itself rather than the copy an index read would make.
            TExprKind::Index { base, index, member } => {
                let at = Self::bracket_before(index.span);
                let place = self.place(base);
                let index = self.lower_expr(index)?;
                // The element of an indexed place, read out of the store's row: a
                // container element is that row, so `v[0]` on a `Vec<Vec<T>>` is a
                // reference to the inner vector.
                let elem = match self.elem_of(expr.ty) {
                    Some(elem) if !elem.is_open() => elem,
                    _ => return Err(()),
                };
                let (elem, projections) = match *member {
                    Some((field, tuple_ty)) => (
                        match tuple_ty { Ty::Tuple(row) => ElemTy::Tuple(row), _ => elem },
                        vec![Projection::Deref, Projection::Field(field)],
                    ),
                    None => (elem, vec![Projection::Deref]),
                };
                let temp = self.temp(Ty::PrimRef { elem, mutable: false });
                self.assign(temp, Rvalue::ElementRef { base: place, index });
                self.panics_at(at);
                Ok((Place { local: temp, projections }, None))
            }
            // A field or a dereference of a value is still a place when the value
            // is materialised into a temporary: `cell.borrow_mut().files.len()`
            // borrows the guard's field through it rather than copying the field
            // out, which for a field that owns a buffer would be a second owner of
            // it. The temporary is handed back so the statement releases the guard
            // at its end, exactly where rustc drops it.
            TExprKind::ReadField { base, deref, index } => {
                let (mut place, owned) = self.receiver_place(base)?;
                if *deref {
                    place.projections.push(Projection::Deref);
                }
                place.projections.push(Projection::Field(*index));
                Ok((place, owned))
            }
            TExprKind::DerefRead { base } => {
                let (mut place, owned) = self.receiver_place(base)?;
                place.projections.push(Projection::Deref);
                Ok((place, owned))
            }
            _ => {
                let value = self.lower_expr(expr)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Use(value));
                Ok((Place { local: temp, projections: Vec::new() }, Some(temp)))
            }
        }
    }

    /// The place a vector expression names, when it names one: the shape a move
    /// has to move *from* rather than copy. A vector built by a call or a
    /// constructor is not one — it has no binding to empty.
    /// The place a value that owns a heap buffer is read from, when the expression
    /// is one: a vector's or a string's three words move whole, so a move is a
    /// statement of its own rather than a load and a store.
    fn owner_place(&mut self, expr: &TExpr) -> Result<Option<Place>, ()> {
        if !matches!(expr.ty, Ty::Vec { .. } | Ty::String) {
            return Ok(None);
        }
        // A move out of a field is its own statement pair — the read, then the cut
        // that empties the slot it came from — so it is not a place a `MoveVec`
        // could take; the `let` that lowered it writes the binding from the copy
        // the pair left. Everything else that names storage is that storage, and
        // printing reads it where it lives.
        self.read_place(expr)
    }

    /// The place an expression reads **through**, walked to the bottom: the same
    /// walk as [`Self::place_of_expr`] plus the one projection that can only be
    /// taken at runtime — an index of a sequence, whose element address is an
    /// `ElementRef` into a temporary.
    ///
    /// An indexed element lives in the sequence's allocation, so a field read out
    /// of it is storage the sequence owns, not a temporary the read may copy and
    /// release. `println!("{}", v[0].i.name)` over a two-field chain copied the
    /// `String` and then freed it, and the vector's own glue freed it again:
    /// `free(): double free detected in tcache 2`. The checker refuses the move
    /// that would empty the element, so every expression that reaches here is a
    /// read of where the value lies.
    fn read_place(&mut self, expr: &TExpr) -> Result<Option<Place>, ()> {
        match &expr.kind {
            // An index whose element is *borrowed where it sits*: the value is the
            // element's address, and the caller's own `Deref` reads through it —
            // the same arrangement `receiver_place` gives a field read.
            TExprKind::IndexRef { base, index, .. } => {
                let at = Self::bracket_before(index.span);
                let place = self.place(base);
                let index = self.lower_expr(index)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::ElementRef { base: place, index });
                self.panics_at(at);
                Ok(Some(Place { local: temp, projections: Vec::new() }))
            }
            // An index read as a value (`buf[i]`): the place is the element itself,
            // which is the address the `ElementRef` computes, dereferenced.
            TExprKind::Index { base, index, member } => {
                let at = Self::bracket_before(index.span);
                let place = self.place(base);
                let index = self.lower_expr(index)?;
                let elem = match self.elem_of(expr.ty) {
                    Some(elem) if !elem.is_open() => elem,
                    _ => return Ok(None),
                };
                let (elem, projections) = match *member {
                    Some((field, tuple_ty)) => (
                        match tuple_ty { Ty::Tuple(row) => ElemTy::Tuple(row), _ => elem },
                        vec![Projection::Deref, Projection::Field(field)],
                    ),
                    None => (elem, vec![Projection::Deref]),
                };
                let temp = self.temp(Ty::PrimRef { elem, mutable: false });
                self.assign(temp, Rvalue::ElementRef { base: place, index });
                self.panics_at(at);
                Ok(Some(Place { local: temp, projections }))
            }
            TExprKind::ReadField { base, deref, index } => {
                let Some(mut place) = self.read_place(base)? else { return Ok(None) };
                if *deref {
                    place.projections.push(Projection::Deref);
                }
                place.projections.push(Projection::Field(*index));
                Ok(Some(place))
            }
            TExprKind::Deref(inner) => {
                if let TExprKind::Borrow { place, .. } = &inner.kind {
                    return Ok(Some(self.place(place)));
                }
                let Some(mut place) = self.read_place(inner)? else { return Ok(None) };
                place.projections.push(Projection::Deref);
                Ok(Some(place))
            }
            _ => Ok(self.place_of_expr(expr)),
        }
    }

    /// The storage an expression names, or `None` when it builds a value.
    ///
    /// A `String` printed as a field of a tuple or a struct is read **through**
    /// this place rather than copied out of it: a copy is a second owner of the
    /// buffer, and the statement's release of that copy frees what the tuple or
    /// struct still owns. `let t = ("z".to_string(), 9); println!("{:?}", t);`
    /// aborted with `free(): double free` for exactly that reason, and the nested
    /// tuple `(("z".to_string(), 9), 5)` needs the walk to recurse through the
    /// field read that names the inner one.
    fn place_of_expr(&self, expr: &TExpr) -> Option<Place> {
        match &expr.kind {
            TExprKind::Local(local) => Some(Place { local: Local(*local), projections: Vec::new() }),
            TExprKind::Read { place } => Some(self.place(place)),
            TExprKind::ReadField { base, deref, index } => {
                let mut place = self.place_of_expr(base)?;
                if *deref {
                    place.projections.push(Projection::Deref);
                }
                place.projections.push(Projection::Field(*index));
                Some(place)
            }
            // `*(&v)` is `v`: the borrow's place is the storage, not a value of
            // its own, so a deref of one names that storage directly. Anything
            // else a deref reads through — a `&Vec` parameter, a `Box` — is its
            // base's place walked through the pointer.
            TExprKind::Deref(inner) => {
                if let TExprKind::Borrow { place, .. } = &inner.kind {
                    return Some(self.place(place));
                }
                let mut place = self.place_of_expr(inner)?;
                place.projections.push(Projection::Deref);
                Some(place)
            }
            _ => None,
        }
    }

    /// The operands of a method call: the receiver `self` first, then the written
    /// arguments. `autoref` is the borrow the declaration's `self` asks for
    /// (`None` for a by-value one). The second answer is the temporary whose
    /// allocation the call is responsible for releasing, and the third the
    /// receiver's own type, which is the type a dispatch is made at.
    ///
    /// Shared by the two ways a call names its callee — a method row that has a
    /// body, and a row a declared bound promises — because the receiver is formed
    /// the same way for both and only the callee differs.
    fn lower_call_operands(
        &mut self,
        receiver: &TExpr,
        autoref: Option<bool>,
        args: &[TExpr],
        callee: Option<DefId>,
    ) -> Result<(Vec<Operand>, Option<Local>, Ty), ()> {
        let mut borrowed_temp: Option<Local> = None;
        let borrowed_ty = receiver.ty;
        let receiver = match autoref {
            // The method takes a reference: borrow the receiver's own
            // place, so a `&mut self` method writes through the caller's
            // value and not through a copy of it.
            // A `&self` on a two-word unsized view needs no borrow to
            // form: `&str` *is* the `{ ptr, len }` pair, and the checker
            // gives the callee that same pair as its `self`, so the value
            // is handed over as it stands.
            // A slice is the same shape for the same reason: `Ty::Slice`
            // is the `{ ptr, len }` pair, and `impl Serialize for [T]`
            // gives its callee that pair as `self`. Borrowing the place
            // instead would hand the callee the *address* of the pair, and
            // `self.len()` would read the address's low word.
            Some(_) if matches!(receiver.ty, Ty::Str | Ty::Slice { .. }) => {
                let value = self.lower_expr(receiver)?;
                let temp = self.temp(receiver.ty);
                self.assign(temp, Rvalue::Use(value));
                Operand::Copy(temp)
            }
            // An unsized object place — `(*p).get()` through a
            // `&dyn Trait`, a `*const dyn Trait` or a `Box<dyn Trait>`.
            // The object's two words are the *pointer's*, and they are
            // not at the data address: borrowing the dereference would
            // hand the callee the object's first word where the pair
            // belongs, so a table read out of the value itself is called
            // through. The pair is the place the dereference reads, or
            // the value the dereference names.
            Some(_) if matches!(receiver.ty, Ty::DynPointee { .. }) => {
                match &receiver.kind {
                TExprKind::Read { place } => {
                    let mut place = self.place(place);
                    if matches!(place.projections.last(), Some(Projection::Deref)) {
                        place.projections.pop();
                    }
                    // The pair the pointer holds, read as a value of the
                    // two-word shape the object is.
                    let Ty::DynPointee { def, row } = receiver.ty else { return Err(()) };
                    let pair = Ty::Dyn {
                        def,
                        row: row.of_like(row.args(), autoref.unwrap_or(false), false, row.markers()),
                    };
                    let temp = self.temp(pair);
                    self.assign(temp, Rvalue::Read(place));
                    Operand::Copy(temp)
                }
                TExprKind::Deref(base) => self.lower_expr(base)?,
                _ => return Err(()),
                }
            }
            Some(_) => {
                let (mut place, owned) = self.receiver_place(receiver)?;
                let mutable = autoref.unwrap_or(false);
                // The type of the borrow the call is handed, which is the
                // receiver's own type under a reference. A struct is a
                // `Ty::Ref` by its def; a number, a `bool`, a `char` or a
                // tuple is a `Ty::PrimRef`, the address of the value — the
                // shape `&0` already has, and what `impl Trait for u64`
                // with `fn m(&self)` asks for.
                let ty = match receiver.ty {
                    Ty::Adt(def) | Ty::Ref { def, .. } => Ty::Ref { def, mutable },
                    // A method reached through a box borrows the value on
                    // the heap: the receiver place walks the box's address
                    // before it is borrowed. A method the box itself
                    // implements — `impl<T> Trait for Box<T>`, whose own
                    // `self` is `&Box<T>` — borrows the box instead, and
                    // what it points at is whatever that impl's parameter
                    // was instantiated with.
                    Ty::Box(id) => {
                        let Some(callee) = callee else { return Err(()) };
                        let owner = self.res.instantiation_of(callee).unwrap_or(callee);
                        let on_the_box =
                            self.res.method_by_def(owner).is_some_and(|method| matches!(method.self_ty, Ty::Box(_)));
                        if on_the_box {
                            match self.store.pointee_index(receiver.ty) {
                                Some(pointee) => Ty::RefTo { pointee, mutable },
                                None => return Err(()),
                            }
                        } else {
                            match self.store.pointee_of(id) {
                                Some(Ty::Adt(def)) => {
                                    place.projections.push(Projection::Deref);
                                    Ty::Ref { def, mutable }
                                }
                                _ => return Err(()),
                            }
                        }
                    }
                    // A parameter's borrow is the reference the store
                    // already spells one with: `&T` is `ParamRef`, and a
                    // parameter has no `pointee` row to read.
                    Ty::Param(index) => Ty::ParamRef { index, mutable },
                    other => match self.elem_of(other) {
                        Some(elem) if !elem.is_open() => Ty::PrimRef { elem, mutable },
                        // `impl Mk for String` with `fn mk(&self)`: the
                        // borrow of a container is the `RefTo` row the
                        // checker already spells a written `&String` with,
                        // so the callee is handed the reference its own
                        // receiver names.
                        _ => match self.store.pointee_index(other) {
                            Some(pointee) => Ty::RefTo { pointee, mutable },
                            None => return Err(()),
                        },
                    },
                };
                let temp = self.temp(ty);
                self.assign(temp, Rvalue::Borrow(place));
                borrowed_temp = owned;
                Operand::Copy(temp)
            }
            None => self.lower_expr(receiver)?,
        };
        let mut operands = vec![receiver];
        for arg in args {
            operands.push(self.lower_expr(arg)?);
        }
        Ok((operands, borrowed_temp, borrowed_ty))
    }

    /// Release what a call's borrowed receiver owned, once the call has returned.
    fn release_borrowed(&mut self, borrowed_temp: Option<Local>, borrowed_ty: Ty) {
        if let Some(local) = borrowed_temp {
            if owns_something(self.store, borrowed_ty) {
                self.defer_temp_drop(local);
            }
        }
    }

    /// Lower one expression to an operand. Control-flow expressions are lowered
    /// into a temporary and returned as a copy of it.
    fn lower_expr(&mut self, expr: &TExpr) -> Result<Operand, ()> {
        self.at = Some(expr.span);
        match &expr.kind {
            TExprKind::Int(value) => Ok(Operand::Int(*value, expr.ty)),
            TExprKind::Unit => Ok(Operand::Unit),
            TExprKind::DeferredInto { .. } => Err(()),
            // A `&str`'s *value* is its exact bytes: the terminator a `printf`
            // format or a message needs belongs to that use, not to the text, and
            // keeping it here would give `"shared"` one address and `b"shared"`
            // another — which is not what rustc does.
            TExprKind::Str(text) => {
                self.mir.literals.push(Literal::data(text.as_bytes().to_vec()));
                Ok(Operand::Str(self.mir.literals.len() as u32 - 1))
            }
            // A reference-typed constant: the value is placed in read-only data
            // and the operand is that address, so nothing is built in the frame.
            TExprKind::AssocConst { self_ty, trait_def, name } => {
                let temp = self.temp(expr.ty);
                self.assign(
                    temp,
                    Rvalue::AssocConst { trait_def: *trait_def, name: name.clone(), self_ty: *self_ty, ty: expr.ty },
                );
                Ok(Operand::Copy(temp))
            }
            TExprKind::AssocFn { self_ty, trait_def, name } => {
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::AssocFn { trait_def: *trait_def, name: name.clone(), self_ty: *self_ty, ty: expr.ty });
                Ok(Operand::Copy(temp))
            }
            TExprKind::ConstData(data) => {
                self.mir.consts.push((expr.ty, data.clone()));
                let index = self.mir.consts.len() as u32 - 1;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::ConstLit { index });
                Ok(Operand::Copy(temp))
            }
            TExprKind::Try { operand, ok, err, convert } => {
                let convert = convert.as_ref().map(|(callee, _)| *callee);
                self.lower_try(expr, operand, *ok, *err, convert)
            }
            TExprKind::Float(value) => Ok(Operand::Float(*value, expr.ty)),
            TExprKind::Bool(value) => Ok(Operand::Bool(*value)),
            TExprKind::Local(local) => {
                // A whole-value use is a move: the checker has already refused a
                // second use, and the value's new owner is the one that drops it.
                // A type that owns nothing has no flag and nothing to clear; an
                // open parameter is guarded by a drop flag because it may own.
                if releases_on_drop(self.store, expr.ty) {
                    self.set_flag(Local(*local), false);
                }
                // A buffer leaves through `MoveVec`, which empties the binding it
                // came from: the scope's own free would otherwise release what the
                // new owner holds.
                if owns_buffer(expr.ty) {
                    let moved = self.temp(expr.ty);
                    self.emit(Statement::MoveVec { from: Place { local: Local(*local), projections: Vec::new() }, to: moved });
                    self.set_flag(Local(*local), false);
                    return Ok(Operand::Copy(moved));
                }
                Ok(Operand::Copy(Local(*local)))
            }
            // A `char` is its scalar value, which codegen prints as an `i32`.
            TExprKind::Char(value) => Ok(Operand::Int(*value as i128, expr.ty)),
            TExprKind::Unary(op, inner) => {
                let value = self.lower_expr(inner)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Unary(*op, value));
                Ok(Operand::Copy(temp))
            }
            // `&&` and `||` are control flow, not instructions: the right-hand
            // side must not run once the left decides the answer, which is why a
            // call that prints in `a && b` prints only when `a` is true.
            TExprKind::Binary(op @ (BinOp::And | BinOp::Or), left, right) => {
                let dest = self.temp(Ty::Bool);
                let left = self.lower_expr(left)?;
                let rhs = self.new_block();
                let join = self.new_block();
                // The short-circuit path's answer is the operator's own: `false`
                // for `&&`, `true` for `||`.
                let decided = matches!(op, BinOp::Or);
                self.assign(dest, Rvalue::Use(Operand::Bool(decided)));
                let (then_bb, else_bb) = match op {
                    BinOp::And => (rhs, join),
                    _ => (join, rhs),
                };
                self.terminate(Terminator::Switch { cond: left, then_bb, else_bb });
                self.switch_to(rhs);
                let right = self.lower_expr(right)?;
                if self.open {
                    self.assign(dest, Rvalue::Use(right));
                    self.terminate(Terminator::Goto(join));
                }
                self.switch_to(join);
                Ok(Operand::Copy(dest))
            }
            // Two `&str`s compare byte for byte through the same kernel loop an
            // `Option<&str>`'s payload comparison uses: this build declares no
            // `PartialEq` for `str` or for the text types, so the operator lowers
            // to the intrinsic. `!=` is the same answer inverted.
            TExprKind::Binary(op @ (BinOp::Eq | BinOp::Ne), left, right)
                if left.ty == Ty::Str && right.ty == Ty::Str =>
            {
                let left = self.lower_expr(left)?;
                let right = self.lower_expr(right)?;
                let equal = self.temp(Ty::Bool);
                self.assign(equal, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::StrEq), args: vec![left, right] });
                if *op == BinOp::Eq {
                    return Ok(Operand::Copy(equal));
                }
                let inverted = self.temp(Ty::Bool);
                self.assign(inverted, Rvalue::Unary(UnOp::Not, Operand::Copy(equal)));
                Ok(Operand::Copy(inverted))
            }
            TExprKind::Binary(op, left, right) => {
                let left = self.lower_expr(left)?;
                let right = self.lower_expr(right)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Binary(*op, left, right));
                // An integer division or remainder is checked at run time, and the
                // frame rustc writes names the expression that failed: rustc points
                // at the binary expression's own start, so that is the span
                // recorded. A float division is `fdiv` and is never a check.
                if matches!(op, BinOp::Div | BinOp::Rem) && matches!(expr.ty, Ty::Int(_)) {
                    self.panics_at(expr.span);
                }
                Ok(Operand::Copy(temp))
            }
            TExprKind::Call { callee, inst, args } => {
                let callee = self.res.instantiation_in(*callee, inst).unwrap_or(*callee);
                let mut operands = Vec::with_capacity(args.len());
                for arg in args {
                    // A vector passed by value is moved into the callee: the
                    // argument leaves the local empty, and whatever the callee does
                    // with the buffer is the whole ownership.
                    match self.owner_place(arg)? {
                        Some(from) => {
                            let temp = self.temp(arg.ty);
                            self.emit(Statement::MoveVec { from, to: temp });
                            operands.push(Operand::Copy(temp));
                        }
                        None => operands.push(self.lower_expr(arg)?),
                    }
                }
                if let Some(intrinsic) = self.store.intrinsic(callee) {
                    return self.lower_intrinsic(intrinsic, expr.ty, operands);
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Func(callee), args: operands });
                Ok(Operand::Copy(temp))
            }
            TExprKind::Assign { place, value } => {
                // The place's type is the value's: the checker refuses an
                // assignment whose two sides differ.
                let value_ty = value.ty;
                let value = self.lower_expr(value)?;
                let place = self.place(place);
                // `x = new` drops what `x` held before it writes: the binding is
                // the value's owner until the store, unless it was moved out.
                let target = place.local;
                let whole_binding = place.projections.is_empty();
                let target_ty = self.mir.locals.get(target.0 as usize).copied();
                let target_owns = target_ty
                    .is_some_and(|ty| releases_on_drop(self.store, ty));
                if whole_binding && target_owns {
                    // A binding that was moved out of holds nothing: its new owner
                    // drops it, and freeing it here as well is a double free
                    // (`let q = *b; b = Box::new(..);`). An `Option` binding
                    // releases the payload behind its tag, not the option itself,
                    // which has no glue (`o = None` drops what `o` held).
                    let flag = self.flag_of(target);
                    match target_ty {
                        Some(Ty::Option { elem }) => self.drop_option_if_held(target, elem, flag),
                        _ => self.drop_if_held(place.clone(), flag),
                    }
                    self.assign(target, Rvalue::Use(value));
                    // A store puts a value back into a binding that was moved out
                    // of.
                    self.set_flag(target, true);
                    return Ok(Operand::Unit);
                }
                if whole_binding {
                    self.assign(target, Rvalue::Use(value));
                    return Ok(Operand::Unit);
                }
                // A field write releases the field's old value. A field is not a
                // binding and carries no flag, so the old value is read out into
                // one: the new value is stored before the old one's glue runs, and
                // a `Drop::drop` that panics here leaves the field holding what the
                // assignment wrote. Dropping in place instead would let the
                // enclosing value's glue release the old value a second time as the
                // panic unwinds, which is a drop of memory that is already gone.
                if releases_on_drop(self.store, value_ty)
                {
                    let old = self.temp(value_ty);
                    self.assign(old, Rvalue::Read(place.clone()));
                    self.emit(Statement::Store { place, value });
                    self.emit(Statement::Drop(Place { local: old, projections: Vec::new() }));
                } else {
                    self.emit(Statement::Store { place, value });
                }
                Ok(Operand::Unit)
            }
            TExprKind::MakeSlice { place, elem, len, .. } => {
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::MakeSlice { place: self.place(place), elem: *elem, len: *len });
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecNew { elem, capacity } => {
                let value = match capacity {
                    None => Rvalue::VecNew { elem: *elem },
                    Some(cap) => Rvalue::VecWithCapacity { elem: *elem, cap: self.lower_expr(cap)? },
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, value);
                self.panics_at(expr.span);
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecPush { base, value } => {
                let place = self.place(base);
                let value = self.lower_expr(value)?;
                self.emit(Statement::Push { base: place, value });
                self.panics_at(expr.span);
                Ok(Operand::Unit)
            }
            TExprKind::StringNew => {
                let temp = self.temp(Ty::String);
                self.assign(temp, Rvalue::StringNew);
                Ok(Operand::Copy(temp))
            }
            TExprKind::StringFrom(source) => {
                let value = self.lower_expr(source)?;
                let temp = self.temp(Ty::String);
                self.assign(temp, Rvalue::StringFrom(value));
                Ok(Operand::Copy(temp))
            }
            TExprKind::StringWithCapacity(source) => {
                let value = self.lower_expr(source)?;
                let temp = self.temp(Ty::String);
                self.assign(temp, Rvalue::StringWithCapacity(value));
                self.panics_at(expr.span);
                Ok(Operand::Copy(temp))
            }
            // `OsStr::from_encoded_bytes_unchecked(bytes)`: the bytes as a
            // text, copied into an owned `String`, boxed as an `OsStr` and
            // handed back as the reference. The box is never freed — a
            // reference owns no drop — so the storage outlives every use,
            // which is what the unchecked signature promises.
            TExprKind::OsStrFromBytes { bytes, pointee } => {
                let prelude = self.store.prelude.ok_or(())?;
                let operand = self.lower_expr(bytes)?;
                let slice_local = self.materialise(operand, bytes.ty);
                let place = Place { local: slice_local, projections: Vec::new() };
                let text = self.temp(Ty::Str);
                self.assign(text, Rvalue::MakeStr(place));
                let owned = self.temp(Ty::String);
                self.assign(owned, Rvalue::StringFrom(Operand::Copy(text)));
                let os_str = self.temp(Ty::Adt(prelude.os_str));
                self.assign(os_str, Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(owned)] });
                let boxed = self.temp(Ty::Box(*pointee));
                self.assign(boxed, Rvalue::Heap(Operand::Copy(os_str)));
                Ok(Operand::Copy(boxed))
            }
            TExprKind::StringPushStr { base, value } => {
                let place = self.place(base);
                let value = self.lower_expr(value)?;
                let sink = self.temp(Ty::Unit);
                self.assign(sink, Rvalue::StrPush { base: place, value });
                Ok(Operand::Unit)
            }
            TExprKind::StringPushChar { base, value } => {
                let place = self.place(base);
                let value = self.lower_expr(value)?;
                let sink = self.temp(Ty::Unit);
                self.assign(sink, Rvalue::CharPush { base: place, value });
                Ok(Operand::Unit)
            }
            // `words[0].push_str(t)`: the same push through the element's address,
            // bounds-checked as a read's is. The place is the one `receiver_place`
            // builds for an indexed receiver — the address dereferenced — so the
            // bytes are appended where the element sits and the sequence keeps the
            // one owner it had. Reading the element out and putting a copy back
            // would give its buffer two owners for the length of the statement.
            TExprKind::StringPushAtIndex { base, index, value, ch } => {
                let base = self.place(base);
                // The receiver's index is evaluated before the pushed value, as
                // rustc evaluates a method's receiver before its arguments.
                let index = self.lower_expr(index)?;
                let Some(elem) = ElemTy::inline_of(Ty::String) else { return Err(()) };
                let address = self.temp(Ty::PrimRef { elem, mutable: true });
                self.assign(address, Rvalue::ElementRef { base, index });
                let place = Place { local: address, projections: vec![Projection::Deref] };
                let value = self.lower_expr(value)?;
                let sink = self.temp(Ty::Unit);
                let pushed = match ch {
                    false => Rvalue::StrPush { base: place, value },
                    true => Rvalue::CharPush { base: place, value },
                };
                self.assign(sink, pushed);
                Ok(Operand::Unit)
            }
            TExprKind::StringInsert { base, at, value } => {
                let place = self.place(base);
                let at = self.lower_expr(at)?;
                let value = self.lower_expr(value)?;
                let sink = self.temp(Ty::Unit);
                self.assign(sink, Rvalue::StrInsert { base: place, at, value });
                self.panics_at(expr.span);
                Ok(Operand::Unit)
            }
            TExprKind::StringRemove { base, at } => {
                let place = self.place(base);
                let at = self.lower_expr(at)?;
                let temp = self.temp(Ty::Char);
                self.assign(temp, Rvalue::StrRemove { base: place, at });
                Ok(Operand::Copy(temp))
            }
            // `s.truncate(new_len)`: the length word written where the three words
            // are. rustc's own `if` and `assert!` are the emitter's, so the place
            // and the answer are the whole of this.
            TExprKind::StringTruncate { base, len } => {
                let place = self.place(base);
                let len = self.lower_expr(len)?;
                let sink = self.temp(Ty::Unit);
                self.assign(sink, Rvalue::StrTruncate { base: place, len });
                self.panics_at(expr.span);
                Ok(Operand::Unit)
            }
            // `s.replace_range(a..b, t)`: rustc evaluates the receiver's place, then
            // the range's ends, then the replacement — the order these three lowerings
            // are in, which is what an end like `s.len()` depends on.
            TExprKind::StringReplaceRange { base, start, end, start_written, end_written, inclusive, value } => {
                let place = self.place(base);
                let start = self.lower_expr(start)?;
                let end = self.lower_expr(end)?;
                let value = self.lower_expr(value)?;
                let sink = self.temp(Ty::Unit);
                self.assign(
                    sink,
                    Rvalue::StrReplaceRange {
                        base: place,
                        start,
                        end,
                        start_written: *start_written,
                        end_written: *end_written,
                        inclusive: *inclusive,
                        value,
                    },
                );
                self.panics_at(expr.span);
                Ok(Operand::Unit)
            }
            TExprKind::StrViewOf { value, field } => {
                let lowered = self.lower_expr(value)?;
                // The value is an address when the view is of an element read
                // through one (`v[0] == "x"`, `v[0].to_str()`): its words are the
                // pointee's. A borrow of a text type is an address too — the
                // pointer the element slot holds — so a field of it is read one
                // dereference in, not at the pointer's own first word.
                let address = matches!(value.ty, Ty::PrimRef { .. } | Ty::RawPtr { .. } | Ty::Ref { .. });
                let local = self.materialise(lowered, value.ty);
                // The view points into the value's buffer. A value the statement
                // built is released at the end of the enclosing statement, and a
                // nested block the statement was lowered through does not end it:
                // the synthesized `trim_start_matches` block hands the view out.
                // A read of storage is not the statement's to release — its owner
                // still frees it.
                let from_storage = matches!(
                    value.kind,
                    TExprKind::Local(_)
                        | TExprKind::Read { .. }
                        | TExprKind::ReadField { .. }
                        | TExprKind::DerefRead { .. }
                        | TExprKind::BoxTake { .. }
                );
                if !from_storage && releases_on_drop(self.store, value.ty) {
                    self.defer_statement_temp(local);
                }
                let mut place = Place { local, projections: Vec::new() };
                if address {
                    place.projections.push(Projection::Deref);
                }
                if let Some(field) = field {
                    place.projections.push(Projection::Field(*field));
                }
                let view = self.temp(Ty::Str);
                self.assign(view, Rvalue::StringView(place));
                Ok(Operand::Copy(view))
            }
            TExprKind::StringView { base, .. } => {
                let place = self.place(base);
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::StringView(place));
                Ok(Operand::Copy(temp))
            }
            // `String::from("abc").as_bytes()`: the string takes a temporary place and
            // the statement releases it, so the view is read inside the window the
            // string lives. The value here is always one the statement built, which is
            // the only shape the checker builds this for.
            TExprKind::StringViewTemporary { value, bytes: _ } => {
                let lowered = self.lower_expr(value)?;
                let held = self.temp(Ty::String);
                self.assign(held, Rvalue::Use(lowered));
                self.set_flag(held, true);
                // The string lives to the end of the enclosing block, not to the end of
                // the statement: a view may be bound (`let v = s.as_bytes();`) and outlive
                // the statement, and a view over a freed buffer is a use-after-free —
                // rustc refuses that spelling with E0716, and this build keeps the string
                // alive instead of implementing the error. Stated in the PR, not hidden.
                if let Some(scope) = self.scopes.last_mut() {
                    scope.locals.push(held);
                } else {
                    self.temps.push(held);
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::StringView(Place { local: held, projections: Vec::new() }));
                Ok(Operand::Copy(temp))
            }
            // `a + b`: the left side's buffer grown by the right side's bytes. The
            // left side is moved in, so the copy that comes back is the only owner
            // of the buffer the two spellings share.
            TExprKind::StringAdd { value, bytes } => {
                let operand = self.lower_expr(value)?;
                let local = self.temp(Ty::String);
                self.assign(local, Rvalue::Use(operand));
                let bytes = self.lower_expr(bytes)?;
                let place = Place { local, projections: Vec::new() };
                let sink = self.temp(Ty::Unit);
                self.assign(sink, Rvalue::StrPush { base: place, value: bytes });
                Ok(Operand::Copy(local))
            }
            TExprKind::Capacity(inner) => {
                let place = self.receiver_place(inner)?.0;
                let temp = self.temp(Ty::Int(IntTy::Usize));
                self.assign(temp, Rvalue::Capacity(place));
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecPop(inner) => {
                let place = self.receiver_place(inner)?.0;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Pop(place));
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecNext(inner) => {
                let place = self.receiver_place(inner)?.0;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::PopFront(place));
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecClear(base) => {
                let place = self.place(base);
                let from = self.release_from(&place, None);
                self.emit(Statement::Clear { base: place, from });
                Ok(Operand::Unit)
            }
            TExprKind::VecReserve { base, additional } => {
                let place = self.place(base);
                let additional = self.lower_expr(additional)?;
                self.emit(Statement::Reserve { base: place, additional });
                self.panics_at(expr.span);
                Ok(Operand::Unit)
            }
            TExprKind::VecSwap { base, i, j } => {
                let place = self.place(base);
                let i = self.lower_expr(i)?;
                let j = self.lower_expr(j)?;
                self.emit(Statement::Swap { base: place, i, j });
                self.panics_at(expr.span);
                Ok(Operand::Unit)
            }
            TExprKind::VecInsert { base, index, value, elem } => {
                let place = self.place(base);
                let index = self.lower_expr(index)?;
                let value = self.lower_expr(value)?;
                self.emit(Statement::Insert { base: place, index, value, elem: *elem });
                self.panics_at(expr.span);
                Ok(Operand::Unit)
            }
            TExprKind::VecRemove { base, index, elem } => {
                let place = self.place(base);
                let index = self.lower_expr(index)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Remove { base: place, index, elem: *elem });
                self.panics_at(expr.span);
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecTruncate { base, len, elem } => {
                let place = self.place(base);
                let len = self.lower_expr(len)?;
                let from = self.release_from(&place, None);
                self.emit(Statement::Truncate { base: place, len, elem: *elem, from });
                Ok(Operand::Unit)
            }
            TExprKind::VecSetLen { base, len } => {
                let place = self.place(base);
                let len = self.lower_expr(len)?;
                self.emit(Statement::SetVecLen { base: place, value: len });
                Ok(Operand::Unit)
            }
            TExprKind::VecDedup { base, elem } => {
                let place = self.place(base);
                self.emit(Statement::Dedup { base: place, elem: *elem });
                Ok(Operand::Unit)
            }
            TExprKind::VecRetain { base, predicate, elem, mutable } => self.lower_vec_retain(base, predicate, *elem, *mutable),
            TExprKind::VecContains { base, needle, elem, eq, through } => {
                self.lower_vec_contains(base, needle, *elem, eq, *through)
            }
            TExprKind::VecReverse { base } => self.lower_vec_reverse(base),
            TExprKind::VecSwapRemove { base, index, elem } => self.lower_vec_swap_remove(base, index, *elem),
            TExprKind::VecSplitOff { base, at, elem } => self.lower_vec_split_off(base, at, *elem, expr.span),
            TExprKind::VecDrain { base, elem } => self.lower_vec_drain(base, *elem),
            TExprKind::OptionTag { value, negated } => {
                // `w.upgrade().is_some()` reads the tag of a value this statement
                // built. Everything but the tag is still here, and when the
                // payload owns something — a counted handle is the case — that is
                // the frame's to release once the tag has been read.
                let ty = value.ty;
                let is_place = self.is_place_expr(value);
                let owned = !is_place && owns_something(self.store, ty);
                // Reading a tag is a borrow of the value, not a move out of it: a
                // binding whose option is asked `is_some` still owns its payload,
                // and the end of its scope is still what releases it.
                let at = match &value.kind {
                    TExprKind::Local(local) if is_place => Place::of(Local(*local)),
                    TExprKind::Read { place } if is_place => self.place(place),
                    _ => {
                        let read = self.lower_expr(value)?;
                        Place::of(self.materialise(read, ty))
                    }
                };
                let temp = self.temp(Ty::Bool);
                self.assign(temp, Rvalue::OptionTag { value: at.clone(), negated: *negated });
                if owned {
                    let held = self.temp(ty);
                    self.assign(held, Rvalue::Use(Operand::Copy(at.local)));
                    self.defer_temp_drop(held);
                }
                Ok(Operand::Copy(temp))
            }
            // `o.as_ref()`: the tag and the payload's address, read where the
            // option already lives. The checker has promised a place, so no copy
            // of the option is made and nothing it owns changes hands.
            // `o.as_ref()` where the option is a field of a reference the
            // expression produced: the reference gets a local of its own — the
            // storage it names belongs to whoever answered it, so nothing but the
            // word is held here — and the payload's address is read through it.
            TExprKind::OptionAsRefThrough { base, projections } => {
                let value = self.lower_expr(base)?;
                let slot = self.temp(base.ty);
                self.assign(slot, Rvalue::Use(value));
                let place = Place {
                    local: slot,
                    projections: projections
                        .iter()
                        .map(|projection| match projection {
                            TProjection::Deref => Projection::Deref,
                            TProjection::Field(index) => Projection::Field(*index),
                        })
                        .collect(),
                };
                let out = self.temp(expr.ty);
                self.assign(out, Rvalue::OptionAsRef(place));
                Ok(Operand::Copy(out))
            }
            TExprKind::OptionAsRef { place } => {
                let out = self.temp(expr.ty);
                self.assign(out, Rvalue::OptionAsRef(self.place(place)));
                Ok(Operand::Copy(out))
            }
            // `o.as_deref()` / `o.as_deref_mut()`: the tag is the option's own,
            // read where the option lives, and the payload's deref step runs only
            // on the arm that holds a payload — the `None` arm has no payload to
            // read, exactly as `map`'s closure does not run there. The deref step
            // is a call the checker resolved (the crate's own `Deref` impl), so
            // its answer is the reference borrowed from the payload, and the
            // `{ i1, T }` / niche'd `Some` is the same rvalue `map` builds.
            TExprKind::OptionAsDeref { place, deref } => {
                let place = self.place(place);
                let elem = match expr.ty {
                    Ty::Option { elem } => elem,
                    Ty::OptRef { elem, .. } => elem,
                    _ => return Err(()),
                };
                let some_bb = self.new_block();
                let none_bb = self.new_block();
                let join = self.new_block();
                let dest = self.temp(expr.ty);
                let tag = self.temp(Ty::Bool);
                self.assign(tag, Rvalue::OptionTag { value: place, negated: false });
                self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: some_bb, else_bb: none_bb });
                self.switch_to(some_bb);
                let value = self.lower_expr(deref)?;
                self.assign(dest, Rvalue::OptionSome(value));
                self.terminate(Terminator::Goto(join));
                self.switch_to(none_bb);
                self.assign(dest, Rvalue::OptionNone { elem });
                self.terminate(Terminator::Goto(join));
                self.switch_to(join);
                Ok(Operand::Copy(dest))
            }
            // `o.copied()` / `o.cloned()`: the option's own tag, then the item read
            // out of the address the payload holds — a copy of the pointee, or the
            // text of a `String` copied into one of its own. The `{ i1, T }` some
            // branch is the rvalue `map` builds, and the `None` arm reads no
            // payload, exactly as `map`'s closure does not run there.
            TExprKind::OptionCopied { value, text } => self.lower_option_copied(expr, value, *text),
            // `o.get_or_insert(v)` / `o.get_or_insert_with(f)`: the value is built
            // where the argument is written — rustc evaluates it whether or not the
            // option already holds one — and written into the option's own slot only
            // on the arm where the tag is clear. The answer is the payload's address
            // read out of that slot, which is what makes a write through it a write
            // into the option. `OptionSome` into a temporary and a store of it is
            // the one path that writes both halves of a tagged option; a niche'd
            // option is its payload, so the same store writes the payload alone.
            TExprKind::OptionGetOrInsert { place, option_ty, value, by_closure } => {
                let place = self.place(place);
                // `get_or_insert_with`'s closure is built before the branch — rustc
                // evaluates the argument whether or not the option holds a payload —
                // and called only on the arm that inserts.
                let called = match by_closure {
                    true => {
                        let callee = self.lower_expr(value)?;
                        Some(self.callable_callee(callee, value.ty)?)
                    }
                    false => None,
                };
                let argument = match by_closure {
                    true => None,
                    false => Some(self.lower_expr(value)?),
                };
                let tag = self.temp(Ty::Bool);
                self.assign(tag, Rvalue::OptionTag { value: place.clone(), negated: false });
                let some_bb = self.new_block();
                let none_bb = self.new_block();
                let join = self.new_block();
                self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: some_bb, else_bb: none_bb });
                self.switch_to(some_bb);
                self.terminate(Terminator::Goto(join));
                self.switch_to(none_bb);
                let inserted = match called {
                    Some(callee) => {
                        let Ty::Option { elem } = *option_ty else { return Err(()) };
                        let slot = self.temp(elem.ty(self.store));
                        self.assign(slot, Rvalue::Call { callee, args: Vec::new() });
                        Operand::Copy(slot)
                    }
                    None => argument.unwrap_or(Operand::Unit),
                };
                let some = self.temp(*option_ty);
                self.assign(some, Rvalue::OptionSome(inserted));
                self.emit(Statement::Store { place: place.clone(), value: Operand::Copy(some) });
                self.terminate(Terminator::Goto(join));
                self.switch_to(join);
                let out = self.temp(expr.ty);
                self.assign(out, Rvalue::Borrow(option_payload_place(&place)));
                Ok(Operand::Copy(out))
            }
            TExprKind::ForVec { var, vec, label, body } => self.lower_for_vec(*var, vec, label.clone(), body),
            TExprKind::ForArray { var, array, label, body } => self.lower_for_array(*var, array, label.clone(), body),
            // `s.as_bytes()`: the same `{ptr, len}` the `&str` already is, read at
            // the slice's type. Nothing is copied and nothing is checked.
            TExprKind::StrAsBytes(inner) => {
                let value = self.lower_expr(inner)?;
                let bytes = self.temp(Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false, raw: false });
                self.assign(bytes, Rvalue::Use(value));
                Ok(Operand::Copy(bytes))
            }
            // `c.encode_utf8(dst)`: the write into the caller's buffer and the
            // `&mut str` over the bytes it laid — one call, because the width the
            // pair's second word carries is the width the write returned.
            TExprKind::CharEncodeUtf8 { value, dst } => {
                let value = self.lower_expr(value)?;
                let dst = self.lower_expr(dst)?;
                let out = self.temp(expr.ty);
                self.assign(
                    out,
                    Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::CharEncodeUtf8), args: vec![value, dst] },
                );
                Ok(Operand::Copy(out))
            }
            // A `char` pattern as the text it spells: the scalar written into a
            // four-byte slot of this frame's — the widest encoding a scalar has —
            // and read back as the pair of words the byte kernels take. The slot
            // is zeroed first so the bytes past the encoding are defined, and the
            // length is the width the encoder returned rather than the slot's.
            TExprKind::CharText(inner) => {
                let code = self.lower_expr(inner)?;
                let byte = Ty::Int(IntTy::U8);
                let buffer = self.temp(Ty::Array { elem: ElemTy::Int(IntTy::U8), len: 4 });
                self.assign(buffer, Rvalue::ArrayRepeat { value: Operand::Int(0, byte), len: 4 });
                let view = self.temp(Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: true, raw: false });
                self.assign(
                    view,
                    Rvalue::MakeSlice { place: Place { local: buffer, projections: Vec::new() }, elem: ElemTy::Int(IntTy::U8), len: 4 },
                );
                let text = self.temp(expr.ty);
                self.assign(
                    text,
                    Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::CharEncodeUtf8), args: vec![code, Operand::Copy(view)] },
                );
                Ok(Operand::Copy(text))
            }
            TExprKind::MapNew { .. } => {
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::MapNew), args: Vec::new() });
                Ok(Operand::Copy(temp))
            }
            TExprKind::MapInsert { map, map_ty, key, value } => {
                let block = self.map_block(map, *map_ty);
                let key = self.lower_expr(key)?;
                let value = self.lower_expr(value)?;
                let temp = self.temp(expr.ty);
                self.assign(
                    temp,
                    Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::MapInsert), args: vec![block, key, value] },
                );
                Ok(Operand::Copy(temp))
            }
            TExprKind::MapGet { map, map_ty, key, mutable } => {
                let block = self.map_block(map, *map_ty);
                let key = self.lower_expr(key)?;
                let callee = match mutable {
                    true => Intrinsic::MapGetMut,
                    false => Intrinsic::MapGet,
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(callee), args: vec![block, key] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::MapContains { map, map_ty, key } => {
                let block = self.map_block(map, *map_ty);
                let key = self.lower_expr(key)?;
                let temp = self.temp(expr.ty);
                self.assign(
                    temp,
                    Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::MapContains), args: vec![block, key] },
                );
                Ok(Operand::Copy(temp))
            }
            TExprKind::MapRemove { map, map_ty, key } => {
                let block = self.map_block(map, *map_ty);
                let key = self.lower_expr(key)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::MapRemove), args: vec![block, key] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::MapLen(inner) => {
                let block = self.map_block_expr(inner)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::MapLen), args: vec![block] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::MapIter { map, map_ty } => {
                let block = self.map_block(map, *map_ty);
                Ok(block)
            }
            // A set is the map's table at value width 0, so every one of these is
            // the table's own call with the element as the key and no value.
            TExprKind::HashSetNew { .. } => {
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::SetNew), args: Vec::new() });
                Ok(Operand::Copy(temp))
            }
            TExprKind::HashSetInsert { set, set_ty, elem } => {
                let block = self.map_block(set, *set_ty);
                let elem = self.lower_expr(elem)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::SetInsert), args: vec![block, elem] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::HashSetContains { set, set_ty, elem } => {
                let block = self.map_block(set, *set_ty);
                let elem = self.lower_expr(elem)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::SetContains), args: vec![block, elem] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::HashSetRemove { set, set_ty, elem } => {
                let block = self.map_block(set, *set_ty);
                let elem = self.lower_expr(elem)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::SetRemove), args: vec![block, elem] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::HashSetLen { set, set_ty } => {
                let block = self.map_block(set, *set_ty);
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::SetLen), args: vec![block] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::HashSetClear { set, set_ty } => {
                let block = self.map_block(set, *set_ty);
                let unit = self.temp(Ty::Unit);
                self.assign(unit, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::SetClear), args: vec![block] });
                Ok(Operand::Copy(unit))
            }
            TExprKind::MapEntryNew { map, map_ty, key, .. } => {
                // An entry is a value the program holds between the two calls: the
                // block and the key it was asked about. The slot is the runtime's to
                // find again, which is why `or_insert` re-probes instead of trusting
                // an index that a growth in between would have moved.
                let block = self.map_block(map, *map_ty);
                let key = self.lower_expr(key)?;
                let temp = self.temp(expr.ty);
                self.assign(
                    temp,
                    Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::MapEntry), args: vec![block, key] },
                );
                Ok(Operand::Copy(temp))
            }
            TExprKind::MapOrInsert { entry, value } => {
                let entry = self.lower_expr(entry)?;
                let value = self.lower_expr(value)?;
                let temp = self.temp(expr.ty);
                self.assign(
                    temp,
                    Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::MapOrInsert), args: vec![entry, value] },
                );
                Ok(Operand::Copy(temp))
            }
            TExprKind::ForMap { key_var, value_var, map, label, body } => {
                self.lower_for_map(*key_var, *value_var, map, label.clone(), body)
            }
            TExprKind::ForBTree { key_var, value_var, map, label, body } => {
                self.lower_for_btree(*key_var, *value_var, map, label.clone(), body)
            }
            TExprKind::ForBTreeSet { var, set, label, body } => self.lower_for_btree_set(*var, set, label.clone(), body),
            TExprKind::ForList { var, list, label, body } => self.lower_for_list(*var, list, label.clone(), body),
            TExprKind::ListPop { list, elem, from_front } => {
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::ListPop { list: self.place(list), elem: *elem, from_front: *from_front });
                Ok(Operand::Copy(temp))
            }
            TExprKind::DequeNew { capacity, .. } => {
                let cap = match capacity {
                    Some(cap) => self.lower_expr(cap)?,
                    None => Operand::Int(0, Ty::Int(IntTy::Usize)),
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::DequeNew), args: vec![cap] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::DequePush { deque, deque_ty, value, front, .. } => {
                let block = self.map_block(deque, *deque_ty);
                let value = self.lower_expr(value)?;
                let callee = match front {
                    true => Intrinsic::DequePushFront,
                    false => Intrinsic::DequePushBack,
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(callee), args: vec![block, value] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::DequePop { deque, front, .. } => {
                let block = self.deque_block_expr(deque)?;
                let callee = match front {
                    true => Intrinsic::DequePopFront,
                    false => Intrinsic::DequePopBack,
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(callee), args: vec![block] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::DequeClear { deque, deque_ty } => {
                let block = self.map_block(deque, *deque_ty);
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::DequeClear), args: vec![block] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::DequeReserve { deque, deque_ty, additional, .. } => {
                let block = self.map_block(deque, *deque_ty);
                let additional = self.lower_expr(additional)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::DequeReserve), args: vec![block, additional] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::DequeLen(inner) => {
                let block = self.deque_block_expr(inner)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::DequeLen), args: vec![block] });
                Ok(Operand::Copy(temp))
            }
            TExprKind::DequeIter { deque, deque_ty } => {
                let block = self.map_block(deque, *deque_ty);
                Ok(block)
            }
            TExprKind::ForDeque { var, deque, label, body, by_value } => self.lower_for_deque(*var, deque, label.clone(), body, *by_value),
            TExprKind::ListClear { list, elem } => {
                let unit = self.temp(Ty::Unit);
                self.assign(unit, Rvalue::ListClear { list: self.place(list), elem: *elem });
                Ok(Operand::Copy(unit))
            }
            TExprKind::Len(receiver) if matches!(receiver.kind, TExprKind::IndexRef { .. }) => {
                let TExprKind::IndexRef { base, index, .. } = &receiver.kind else { unreachable!() };
                let base = self.place(base);
                let index = self.lower_expr(index)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::ElementLen { base, index });
                self.panics_at(expr.span);
                Ok(Operand::Copy(temp))
            }
            TExprKind::Len(receiver) => {
                let place = match &receiver.kind {
                    TExprKind::Local(local) => Place { local: Local(*local), projections: Vec::new() },
                    TExprKind::Read { place } => self.place(place),
                    _ => {
                        let value = self.lower_expr(receiver)?;
                        let temp = self.temp(receiver.ty);
                        self.assign(temp, Rvalue::Use(value));
                        // The receiver is a value this statement built, so its
                        // glue is the statement's: `vec![1, 2].len()` allocates a
                        // buffer and reads one word of it, and a temporary that
                        // nothing releases loses those 8 bytes (valgrind's
                        // "definitely lost"). Registering it on `temps` releases
                        // it where the statement ends, which is rustc's scope for
                        // a temporary in an expression statement.
                        // Only a value the statement built. A read of storage — a local,
                        // a place, a field, a deref — is a copy of that storage's words,
                        // and releasing it frees what the storage still owns: `(*a).len()`
                        // on an `Arc<Vec<u8>>` is a double free without this, and the
                        // copy's own words are the `Arc`'s business. A shape not listed
                        // here keeps its temporary unregistered, so the worst it can do
                        // is hold a buffer a little longer.
                        let from_storage = matches!(
                            receiver.kind,
                            TExprKind::Local(_)
                                | TExprKind::Read { .. }
                                | TExprKind::ReadField { .. }
                                | TExprKind::DerefRead { .. }
                                | TExprKind::BoxTake { .. }
                        );
                        let built = !from_storage;
                        if built && (releases_on_drop(self.store, receiver.ty)) {
                            self.set_flag(temp, true);
                            self.temps.push(temp);
                        }
                        Place { local: temp, projections: Vec::new() }
                    }
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Len(place));
                Ok(Operand::Copy(temp))
            }
            TExprKind::Array(elements) => {
                let mut operands = Vec::with_capacity(elements.len());
                for element in elements {
                    operands.push(self.lower_expr(element)?);
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::ArrayLiteral(operands));
                Ok(Operand::Copy(temp))
            }
            // A tuple is an untagged aggregate: its fields in order, with no
            // variant slot, which is exactly how a struct with tuple fields is
            // built.
            TExprKind::Tuple(elements) => {
                let mut operands = Vec::with_capacity(elements.len());
                for element in elements {
                    operands.push(self.lower_expr(element)?);
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Aggregate { variant: None, fields: operands });
                Ok(Operand::Copy(temp))
            }
            TExprKind::Repeat { value, len } => {
                let value = self.lower_expr(value)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::ArrayRepeat { value, len: *len });
                Ok(Operand::Copy(temp))
            }
            TExprKind::Index { base, index, member } => {
                let at = Self::bracket_before(index.span);
                let index = self.lower_expr(index)?;
                let place = self.place(base);
                if let Some((field, tuple_ty)) = *member {
                    let held = self.temp(tuple_ty);
                    self.assign(held, Rvalue::Index { base: place, index });
                    let dest = self.temp(expr.ty);
                    self.assign(dest, Rvalue::Read(Place { local: held, projections: vec![Projection::Field(field)] }));
                    self.panics_at(at);
                    Ok(Operand::Copy(dest))
                } else {
                    let temp = self.temp(expr.ty);
                    self.assign(temp, Rvalue::Index { base: place, index });
                    self.panics_at(at);
                    Ok(Operand::Copy(temp))
                }
            }
            // `vec![1, 2][0]`: the base is a value, so it takes a temporary place for
            // the statement — the same slot `Len` materialises its receiver into — and
            // the read is the one an index of a place already is.
            TExprKind::IndexTemporary { base, index, deref } => {
                let value = self.lower_expr(base)?;
                let held = self.temp(base.ty);
                self.assign(held, Rvalue::Use(value));
                // Only a value the statement built is released here: a read of storage is
                // a copy of that storage's words, and releasing a copy frees what the
                // storage still owns.
                let from_storage = matches!(
                    base.kind,
                    TExprKind::Local(_)
                        | TExprKind::Read { .. }
                        | TExprKind::ReadField { .. }
                        | TExprKind::DerefRead { .. }
                        | TExprKind::BoxTake { .. }
                );
                if !from_storage && (releases_on_drop(self.store, base.ty)) {
                    self.set_flag(held, true);
                    self.temps.push(held);
                }
                let index = self.lower_expr(index)?;
                // `(&[10, 20, 30])[1]`: the slot holds a reference, so the index
                // walks the word it names and the element is read through it.
                let projections = if *deref { vec![Projection::Deref] } else { Vec::new() };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Index { base: Place { local: held, projections }, index });
                self.panics_at(Self::bracket_after(base.span));
                Ok(Operand::Copy(temp))
            }
            TExprKind::IndexAssign { base, index, value } => {
                // An assignment evaluates its value before the place it writes,
                // so an index with an effect runs after the value's, as rustc's
                // does.
                let at = Self::bracket_before(index.span);
                let value = self.lower_expr(value)?;
                let index = self.lower_expr(index)?;
                self.emit(Statement::StoreIndex { base: self.place(base), index, value });
                self.panics_at(at);
                Ok(Operand::Unit)
            }
            TExprKind::SliceRange { base, start, end, inclusive, .. } => {
                // Both ends are read before the subslice exists; a missing end is
                // the base's own length, which is why it is a `Len` here and not a
                // constant.
                let at = match start {
                    Some(start) => Self::bracket_before(start.span),
                    None => expr.span,
                };
                let base = self.place(base);
                let start = match start {
                    Some(start) => self.lower_expr(start)?,
                    None => Operand::Int(0, Ty::Int(IntTy::Usize)),
                };
                let end = match end {
                    Some(end) => self.lower_expr(end)?,
                    None => {
                        let len = self.temp(Ty::Int(IntTy::Usize));
                        self.assign(len, Rvalue::Len(base.clone()));
                        Operand::Copy(len)
                    }
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::SliceRange { base, start, end, inclusive: *inclusive });
                self.panics_at(at);
                Ok(Operand::Copy(temp))
            }
            TExprKind::ForRange { var, start, end, inclusive, reversed, label, body } => {
                self.lower_for_range(*var, start, end, *inclusive, *reversed, label.clone(), body)
            }
            TExprKind::ForSlice { var, slice, by_ref, label, body } => {
                self.lower_for_slice(*var, slice, *by_ref, label.clone(), body)
            }
            TExprKind::ForChars { var, string, label, body } => self.lower_for_chars(*var, string, label.clone(), body),
            TExprKind::ForCharIndices { index_var, char_var, string, label, body } => {
                self.lower_for_char_indices(*index_var, *char_var, string, label.clone(), body)
            }
            TExprKind::ForSplit { var, split, label, body } => self.lower_for_split(*var, split, label.clone(), body),
            TExprKind::ForReadDir { var, iter, result, ok, err, label, body } => {
                self.lower_for_read_dir(*var, iter, *result, *ok, *err, label.clone(), body)
            }
            TExprKind::Read { place } => {
                // A read of a *one-dereference* place whose own value is the
                // pair — `(*q)` where `q: &dyn T`, `*const dyn T` or `Box<dyn T>`
                // — is that pair: the object lives in the pointer's two words and
                // not at the address they name, so the dereference is what the
                // pointer already did. A place one level further in (`(*x)` where
                // `x: &&dyn T`) reads the *slot*, which really does hold the pair
                // at that address, and a read of that is a read.
                if is_object_pair(expr.ty)
                    && place.projections.len() == 1
                    && matches!(place.projections[0], TProjection::Deref)
                    && is_object_pair(self.mir.locals[place.local as usize])
                {
                    let temp = self.temp(expr.ty);
                    self.assign(temp, Rvalue::Read(Place { local: Local(place.local), projections: Vec::new() }));
                    return Ok(Operand::Copy(temp));
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Read(self.place(place)));
                Ok(Operand::Copy(temp))
            }
            // A value moved out of a place: the read takes it, and the cut leaves
            // the slot it came from naming nothing, so the glue that releases the
            // place at the end of the scope frees nothing this frame no longer
            // owns. The two statements are writes to storage and neither calls
            // out, so no panic can land between them and the value is never owned
            // by both. A panic that unwinds through a cut is not covered: this
            // build aborts on panic and `catch_unwind` does not restore a stack.
            TExprKind::Move { place } => {
                let place = self.place(place);
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Read(place.clone()));
                // The place gives the whole value up, so whatever `Drop` its type has
                // belongs to the copy now: without this the binding's own release runs
                // its glue over emptied storage, which a destructor observes (a
                // `Drop` that prints runs twice). A move out of a field leaves the
                // fields around it the parent's, so only a whole place clears.
                if place.projections.is_empty() {
                    self.set_flag(place.local, false);
                } else {
                    self.note_moved_field(&place);
                }
                self.emit(Statement::Inert(place));
                Ok(Operand::Copy(temp))
            }
            TExprKind::Deref(inner) => {
                // `*q` where `q` is a trait object's pair is that pair: the
                // object is the pointer's two words, and reading them at the data
                // address takes the value's first word for a table.
                if is_object_pair(expr.ty) && is_object_pair(inner.ty) {
                    return self.lower_expr(inner);
                }
                let pointer = self.lower_expr(inner)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Deref(pointer));
                Ok(Operand::Copy(temp))
            }
            TExprKind::DerefAssign { ptr, value } => {
                let pointer = self.lower_expr(ptr)?;
                let value = self.lower_expr(value)?;
                // The address is a local of its own: `Store` walks a place, and a
                // pointer read out of a temporary would have no place to walk.
                let slot = self.temp(ptr.ty);
                self.assign(slot, Rvalue::Use(pointer));
                self.emit(Statement::Store { place: Place { local: slot, projections: vec![Projection::Deref] }, value });
                Ok(Operand::Unit)
            }
            TExprKind::Cast { value, to } => {
                let value = self.lower_expr(value)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Cast { value, to: *to });
                Ok(Operand::Copy(temp))
            }
            // `E::B as u8`: the tag the value carries, read where it lives.
            TExprKind::Discriminant { value } => {
                let (place, _owned) = self.receiver_place(value)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Discriminant(place));
                Ok(Operand::Copy(temp))
            }
            TExprKind::TempRef { value, mutable } => {
                // A byte literal is read-only data rather than a value that needs a
                // slot: its bytes go in the table and the reference is their
                // address, so the address is the same wherever the literal is
                // written — including in a `static`, which every body that reads
                // it materialises for itself. A `&mut` keeps its slot: the caller
                // may write through it.
                if let Some(bytes) = busty_typeck::byte_blob(value).filter(|_| !*mutable) {
                    let (index, len) = (self.mir.literals.len() as u32, bytes.len() as u64);
                    self.mir.literals.push(Literal::data(bytes));
                    let temp = self.temp(expr.ty);
                    self.assign(temp, Rvalue::BytesLit { index, len });
                    return Ok(Operand::Copy(temp));
                }
                // The value gets a slot of its own so there is an address to take:
                // the borrow of a temporary is the borrow of that slot.
                let inner_ty = value.ty;
                let from_storage = matches!(
                    value.kind,
                    TExprKind::Local(_)
                        | TExprKind::Read { .. }
                        | TExprKind::ReadField { .. }
                        | TExprKind::DerefRead { .. }
                        | TExprKind::BoxTake { .. }
                );
                let lowered = self.lower_expr(value)?;
                let slot = self.temp(inner_ty);
                self.assign(slot, Rvalue::Use(lowered));
                // The slot holds a value this statement built, so its glue is the
                // statement's: `take(&Noisy(String::from("hi")))` allocates a
                // buffer the callee reads for the length of the call, and a slot
                // nothing releases loses it (valgrind's "definitely lost" on the
                // bytes, and the `Drop` of a wrapper never runs — rustc prints its
                // line at the end of the statement). Registering it on `temps`
                // releases it after the statement, which is rustc's scope for a
                // temporary in an expression. A value that is a copy of *storage*
                // is not registered for the same reason the receiver path does not:
                // releasing it would free what that storage still owns.
                let built = !from_storage;
                if built && (releases_on_drop(self.store, inner_ty)) {
                    self.defer_temp_drop(slot);
                }
                // A slot retyped as a slice (`b"…" ` where `&[u8]` is
                // wanted): the slice is made from the slot, as a bare
                // `&arr` makes one, rather than borrowed thin.
                if let (Ty::Slice { elem, .. }, Ty::Array { len, .. }) = (expr.ty, inner_ty) {
                    let temp = self.temp(expr.ty);
                    self.assign(temp, Rvalue::MakeSlice { place: Place { local: slot, projections: Vec::new() }, elem, len });
                    return Ok(Operand::Copy(temp));
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Borrow(Place { local: slot, projections: Vec::new() }));
                Ok(Operand::Copy(temp))
            }
            // The same slot as `TempRef`, but a slot the enclosing **block** owns
            // rather than the statement: a `let` initialiser's borrow keeps the
            // temporary alive as long as the binding (rustc's temporary-lifetime
            // extension), and the read happens after the call that built it has
            // returned. Registering it on the scope drops it where the block ends,
            // after the binding, exactly where rustc's temporary dies.
            //
            // The block is the one the binding is declared in, not the innermost
            // one lowering is inside: rustc's rule extends the temporary past the
            // expression it was written in, so `let r = if c { &t } else { &u }`
            // releases both at the end of the `let`'s block, and a slot registered
            // on the branch's scope would be released where the branch ends —
            // before the binding is read, which is the whole defect.
            TExprKind::TempExtRef { value, shape, mutable: _ } => {
                let inner_ty = value.ty;
                let lowered = self.lower_expr(value)?;
                let slot = self.temp(inner_ty);
                self.assign(slot, Rvalue::Use(lowered));
                if releases_on_drop(self.store, inner_ty) {
                    self.set_flag(slot, true);
                    let owner = self.extended_into.unwrap_or(self.scopes.len().saturating_sub(1));
                    if let Some(scope) = self.scopes.get_mut(owner) {
                        scope.locals.push(slot);
                    }
                }
                let place = Place { local: slot, projections: Vec::new() };
                // A slot retyped as a slice (`let s: &[i64] = &[3, 9, 4];`): the
                // slice's two words are made from the slot, as a bare `&arr` makes
                // them, rather than borrowing the array thin.
                if let (Ty::Slice { elem, .. }, Ty::Array { len, .. }) = (expr.ty, inner_ty) {
                    if matches!(shape, busty_typeck::TempShape::Whole) {
                        let made = self.temp(expr.ty);
                        self.assign(made, Rvalue::MakeSlice { place, elem, len });
                        return Ok(Operand::Copy(made));
                    }
                }
                if let (Ty::Slice { elem, .. }, Ty::Vec { .. }) = (expr.ty, inner_ty) {
                    if matches!(shape, busty_typeck::TempShape::Whole) {
                        let usize_ty = Ty::Int(IntTy::Usize);
                        let len = self.temp(usize_ty);
                        self.assign(len, Rvalue::Len(place.clone()));
                        let made = self.temp(expr.ty);
                        self.assign(made, Rvalue::SliceRange {
                            base: place,
                            start: Operand::Int(0, usize_ty),
                            end: Operand::Copy(len),
                            inclusive: false,
                        });
                        let _ = elem;
                        return Ok(Operand::Copy(made));
                    }
                }
                let temp = self.temp(expr.ty);
                let borrowed = match shape {
                    busty_typeck::TempShape::Whole => Rvalue::Borrow(place),
                    busty_typeck::TempShape::Field(index) => {
                        Rvalue::Borrow(Place { local: slot, projections: vec![Projection::Field(*index)] })
                    }
                    // Bounds checked where the borrow is taken, exactly as a
                    // borrow of an indexed place is.
                    busty_typeck::TempShape::Element(index) => {
                        let index = self.lower_expr(index)?;
                        Rvalue::ElementRef { base: place, index }
                    }
                };
                self.assign(temp, borrowed);
                Ok(Operand::Copy(temp))
            }
            TExprKind::SliceGet { base, index, checked, .. } => {
                let place = self.place(base);
                let index = self.lower_expr(index)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::ElementGet { base: place, index, checked: *checked });
                Ok(Operand::Copy(temp))
            }
            // `bytes.as_slice().first()`: the base is a value — a slice's pair of
            // words — so it takes a temporary place for the statement, the slot
            // `Len` materialises its receiver into, and the read is the checked
            // element read `get` answers. `last`'s index is the length minus one,
            // which wraps to `usize::MAX` on an empty sequence and misses the
            // bound exactly as rustc's `checked_sub` does. The slot holds a view
            // and owns no buffer, so nothing is registered for release.
            TExprKind::SliceGetTemporary { base, last } => {
                let value = self.lower_expr(base)?;
                let held = self.temp(base.ty);
                self.assign(held, Rvalue::Use(value));
                let place = Place { local: held, projections: Vec::new() };
                let usize_ty = Ty::Int(IntTy::Usize);
                let index = if *last {
                    let len = self.temp(usize_ty);
                    self.assign(len, Rvalue::Len(place.clone()));
                    let at = self.temp(usize_ty);
                    self.assign(at, Rvalue::Binary(BinOp::Sub, Operand::Copy(len), Operand::Int(1, usize_ty)));
                    Operand::Copy(at)
                } else {
                    Operand::Int(0, usize_ty)
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::ElementGet { base: place, index, checked: true });
                Ok(Operand::Copy(temp))
            }
            TExprKind::SliceDataPtr { value } => {
                let value = self.lower_expr(value)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::SliceDataPtr(value));
                Ok(Operand::Copy(temp))
            }
            TExprKind::IndexRef { base, index, .. } => {
                let at = Self::bracket_before(index.span);
                let place = self.place(base);
                let index = self.lower_expr(index)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::ElementRef { base: place, index });
                self.panics_at(at);
                Ok(Operand::Copy(temp))
            }
            TExprKind::UnwrapOr { value, default } => {
                let value = self.lower_expr(value)?;
                let default = self.lower_expr(default)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::UnwrapOr { value, default });
                Ok(Operand::Copy(temp))
            }
            TExprKind::IntMethod { op, value, arg, arg2 } => {
                let value = self.lower_expr(value)?;
                let arg = match arg {
                    Some(arg) => Some(self.lower_expr(arg)?),
                    None => None,
                };
                let arg2 = match arg2 {
                    Some(arg) => Some(self.lower_expr(arg)?),
                    None => None,
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::IntMethod { op: *op, value, arg, arg2 });
                self.panics_at(expr.span);
                Ok(Operand::Copy(temp))
            }
            TExprKind::PtrOffset { value, count } => {
                let value = self.lower_expr(value)?;
                let count = self.lower_expr(count)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::PtrOffset { value, count });
                Ok(Operand::Copy(temp))
            }
            TExprKind::PtrCopy { src, dst, count, overlapping } => {
                let src = self.lower_expr(src)?;
                let dst = self.lower_expr(dst)?;
                let count = self.lower_expr(count)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::PtrCopy { src, dst, count, overlapping: *overlapping });
                Ok(Operand::Copy(temp))
            }
            TExprKind::PtrWriteBytes { dst, value, count } => {
                let dst = self.lower_expr(dst)?;
                let value = self.lower_expr(value)?;
                let count = self.lower_expr(count)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::PtrWriteBytes { dst, value, count });
                Ok(Operand::Copy(temp))
            }
            TExprKind::Borrow { place, .. } => {
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Borrow(self.place(place)));
                Ok(Operand::Copy(temp))
            }
            // `*value`: the base's value goes into a temporary and the read walks
            // through the address it holds. A standard smart pointer's word is
            // read out before this by the checker, which is the one place that
            // knows where it sits.
            TExprKind::DerefRead { base } => {
                let value = self.lower_expr(base)?;
                let temp = self.temp(base.ty);
                self.assign(temp, Rvalue::Use(value));
                let mut projections = Vec::new();
                projections.push(Projection::Deref);
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::Read(Place { local: temp, projections }));
                Ok(Operand::Copy(dest))
            }
            // The **address** of a field rather than a read of it: `&w.f` where
            // the field is reached through a user `Deref`. The walk is the field
            // read's — the base is materialised only when it is not already a
            // place — and the borrow is taken of the field inside it, so the
            // reference points into the value rather than at a copy of the field.
            TExprKind::FieldRef { base, deref, index, mutable: _ } => {
                let mut place = match self.read_place(base)? {
                    Some(place) => place,
                    None => {
                        let value = self.lower_expr(base)?;
                        let temp = self.temp(base.ty);
                        self.assign(temp, Rvalue::Use(value));
                        if owns_something(self.store, base.ty) {
                            self.defer_temp_drop(temp);
                        }
                        Place { local: temp, projections: Vec::new() }
                    }
                };
                if *deref {
                    place.projections.push(Projection::Deref);
                }
                place.projections.push(Projection::Field(*index));
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::Borrow(place));
                Ok(Operand::Copy(dest))
            }
            TExprKind::ReadField { base, deref, index } => {
                // **A payload printer borrows; it never copies.** `{:?}` of a
                // tuple is lowered as one field read per member, and reading a
                // field off a *place* reads through that place — a copy of the
                // base first would be a second owner of everything the base
                // holds, and the statement's release of that copy frees what the
                // binding still owns. `let t = ("z".to_string(), 9);
                // println!("{:?}", t);` aborted with `free(): double free` from
                // exactly that: the copy's `String` freed at the statement's end
                // and the binding's tuple glue freeing the same bytes after.
                //
                // Clearing the copy's drop flag does not help — the release on
                // this path is not consulting it — so the copy is not made at
                // all when the base can be named as a place.
                if let Some(mut place) = self.read_place(base)? {
                    if *deref {
                        place.projections.push(Projection::Deref);
                    }
                    place.projections.push(Projection::Field(*index));
                    let dest = self.temp(expr.ty);
                    self.assign(dest, Rvalue::Read(place));
                    return Ok(Operand::Copy(dest));
                }
                let value = self.lower_expr(base)?;
                let temp = self.temp(base.ty);
                self.assign(temp, Rvalue::Use(value));
                let mut projections = Vec::new();
                if *deref {
                    projections.push(Projection::Deref);
                }
                projections.push(Projection::Field(*index));
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::Read(Place { local: temp, projections }));
                // The base was a temporary: whatever it still owns (its other
                // fields, or the allocation a box points at) is released at the
                // end of the enclosing statement, which is where rustc releases
                // it — after the arms of a `match` on the copied field have run,
                // not before them. The read only copied the field out.
                if owns_something(self.store, base.ty) {
                    self.defer_temp_drop(temp);
                }
                Ok(Operand::Copy(dest))
            }
            // A field moved out of a temporary. The base gets a local of its own —
            // rustc's model is that every `f().field` reads a place of the
            // temporary anyway — the field is read out of it, and the slot it left
            // is emptied so the temporary's own release at the end of the statement
            // finds nothing to free there. `deref` is the box's one projection: the
            // field is the pointee's, behind the address the box holds.
            TExprKind::FieldMove { base, deref, index } => {
                let value = self.lower_expr(base)?;
                let temp = self.temp(base.ty);
                self.assign(temp, Rvalue::Use(value));
                let mut projections = Vec::new();
                if *deref {
                    projections.push(Projection::Deref);
                }
                projections.push(Projection::Field(*index));
                let source = Place { local: temp, projections };
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::Read(source.clone()));
                self.note_moved_field(&source);
                self.emit(Statement::Inert(source));
                if owns_something(self.store, base.ty) {
                    self.defer_temp_drop(temp);
                }
                Ok(Operand::Copy(dest))
            }
            TExprKind::Some(value) => {
                let value = self.lower_expr(value)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::OptionSome(value));
                Ok(Operand::Copy(dest))
            }
            TExprKind::None { elem } => {
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::OptionNone { elem: *elem });
                Ok(Operand::Copy(dest))
            }
            TExprKind::OptionUnwrapOr { option, default } => {
                let option = self.lower_expr(option)?;
                let default = self.lower_expr(default)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::OptionUnwrapOr { option, default });
                Ok(Operand::Copy(dest))
            }
            // The closure is built where the argument is written — rustc evaluates
            // it before the call decides which arm to take — and called only where
            // there is no payload.
            // `o.or_else(|| ..)`: the option itself when its tag is set, the
            // closure's answer otherwise. Nothing is read out of the payload —
            // the branch that keeps the option hands the whole value over — so
            // this is the one adapter that needs no codegen of its own.
            TExprKind::OptionOrElse { option, closure } => {
                let value = self.lower_expr(option)?;
                let held = self.temp(option.ty);
                self.assign(held, Rvalue::Use(value));
                let callee = self.lower_expr(closure)?;
                let callee_ty = closure.ty;
                let (some_bb, none_bb, join) = (self.new_block(), self.new_block(), self.new_block());
                let dest = self.temp(expr.ty);
                let tag = self.temp(Ty::Bool);
                self.assign(tag, Rvalue::OptionTag { value: Place::of(held), negated: false });
                self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: some_bb, else_bb: none_bb });
                self.switch_to(some_bb);
                self.assign(dest, Rvalue::Use(Operand::Copy(held)));
                self.terminate(Terminator::Goto(join));
                self.switch_to(none_bb);
                let callee = match callee_ty {
                    Ty::FnItem(def) => Callee::Func(def),
                    Ty::FnPtr(_) => Callee::Ptr(callee),
                    Ty::Closure(_) => Callee::Closure(callee),
                    _ => return Err(()),
                };
                self.assign(dest, Rvalue::Call { callee, args: Vec::new() });
                self.terminate(Terminator::Goto(join));
                self.switch_to(join);
                Ok(Operand::Copy(dest))
            }
            TExprKind::OptionMapOr { option, default, f } => {
                // The default is a *value*, lowered before the branch: `map_or`
                // evaluates it whether or not the option has a payload, which is
                // the whole difference between it and `map_or_else`.
                let fallback = self.lower_expr(default)?;
                let held_fallback = self.temp(default.ty);
                self.assign(held_fallback, Rvalue::Use(fallback));
                let value = self.lower_expr(option)?;
                let held = self.temp(option.ty);
                self.assign(held, Rvalue::Use(value));
                let callee = self.lower_expr(f)?;
                let callee_ty = f.ty;
                // An `Option<&T>` payload is a reference, and the closure takes the
                // reference the option holds rather than the pointee: the payload
                // temp carries that reference's type, as `map`'s does.
                let payload_ty = match option.ty {
                    Ty::Option { elem } => elem.ty(self.store),
                    Ty::OptRef { elem, mutable, raw } => Ty::optref_payload(elem, mutable, raw),
                    _ => return Err(()),
                };
                let some_bb = self.new_block();
                let none_bb = self.new_block();
                let join = self.new_block();
                let dest = self.temp(expr.ty);
                let tag = self.temp(Ty::Bool);
                self.assign(tag, Rvalue::OptionTag { value: Place::of(held), negated: false });
                self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: some_bb, else_bb: none_bb });
                self.switch_to(some_bb);
                let payload = self.temp(payload_ty);
                self.assign(payload, Rvalue::OptionPayload(Place::of(held)));
                let callee = self.callable_callee(callee, callee_ty)?;
                self.assign(dest, Rvalue::Call { callee, args: vec![Operand::Copy(payload)] });
                self.terminate(Terminator::Goto(join));
                self.switch_to(none_bb);
                self.assign(dest, Rvalue::Use(Operand::Copy(held_fallback)));
                self.terminate(Terminator::Goto(join));
                self.switch_to(join);
                Ok(Operand::Copy(dest))
            }
            TExprKind::OptionUnwrapOrElse { option, closure } => {
                let value = self.lower_expr(option)?;
                let held = self.temp(option.ty);
                self.assign(held, Rvalue::Use(value));
                let callee = self.lower_expr(closure)?;
                let callee_ty = closure.ty;
                let some_bb = self.new_block();
                let none_bb = self.new_block();
                let join = self.new_block();
                let dest = self.temp(expr.ty);
                let tag = self.temp(Ty::Bool);
                self.assign(tag, Rvalue::OptionTag { value: Place::of(held), negated: false });
                self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: some_bb, else_bb: none_bb });
                self.switch_to(some_bb);
                self.assign(dest, Rvalue::OptionPayload(Place::of(held)));
                self.terminate(Terminator::Goto(join));
                self.switch_to(none_bb);
                let callee = match callee_ty {
                    Ty::FnItem(def) => Callee::Func(def),
                    Ty::FnPtr(_) => Callee::Ptr(callee),
                    Ty::Closure(_) => Callee::Closure(callee),
                    _ => return Err(()),
                };
                self.assign(dest, Rvalue::Call { callee, args: Vec::new() });
                self.terminate(Terminator::Goto(join));
                self.switch_to(join);
                Ok(Operand::Copy(dest))
            }
            // `o.filter(f)`: the tag decides, and the predicate runs only where
            // there is a payload to test.
            TExprKind::OptionFilter { option, predicate } => {
                let value = self.lower_expr(option)?;
                let held = self.temp(option.ty);
                self.assign(held, Rvalue::Use(value));
                let callee = self.lower_expr(predicate)?;
                let callee_ty = predicate.ty;
                let (elem, payload_ty, borrowed_ty) = match option.ty {
                    Ty::Option { elem } => {
                        let borrowed_ty = match elem {
                            busty_store::ElemTy::Adt(def) => Ty::Ref { def, mutable: false },
                            other => Ty::PrimRef { elem: other, mutable: false },
                        };
                        (elem, elem.ty(self.store), Some(borrowed_ty))
                    }
                    Ty::OptRef { elem, mutable, raw } => {
                        let payload_ty = Ty::optref_payload(elem, mutable, raw);
                        let borrowed_ty = Ty::RefTo {
                            pointee: self.store.pointees.iter().position(|inner| *inner == payload_ty).map(|at| at as u32).unwrap_or(0),
                            mutable: false,
                        };
                        (elem, payload_ty, Some(borrowed_ty))
                    }
                    _ => return Err(()),
                };
                let some_bb = self.new_block();
                let none_bb = self.new_block();
                let keep_bb = self.new_block();
                let join = self.new_block();
                let dest = self.temp(expr.ty);
                let tag = self.temp(Ty::Bool);
                self.assign(tag, Rvalue::OptionTag { value: Place::of(held), negated: false });
                self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: some_bb, else_bb: none_bb });
                self.switch_to(some_bb);
                let payload = self.temp(payload_ty);
                self.assign(payload, Rvalue::OptionPayload(Place::of(held)));
                let seen = match borrowed_ty {
                    Some(borrowed_ty) => {
                        let borrowed = self.temp(borrowed_ty);
                        self.assign(borrowed, Rvalue::Borrow(Place { local: payload, projections: Vec::new() }));
                        borrowed
                    }
                    None => payload,
                };
                let callee = match callee_ty {
                    Ty::FnItem(def) => Callee::Func(def),
                    Ty::FnPtr(_) => Callee::Ptr(callee),
                    Ty::Closure(_) => Callee::Closure(callee),
                    _ => return Err(()),
                };
                let keeps = self.temp(Ty::Bool);
                self.assign(keeps, Rvalue::Call { callee, args: vec![Operand::Copy(seen)] });
                self.terminate(Terminator::Switch { cond: Operand::Copy(keeps), then_bb: keep_bb, else_bb: none_bb });
                self.switch_to(keep_bb);
                // The filtered option is the value that was already held: keeping
                // it copies the option itself, which is right for the niched
                // `Option<&T>` as well as the tagged `Option<T>`.
                self.assign(dest, Rvalue::Read(Place::of(held)));
                self.terminate(Terminator::Goto(join));
                self.switch_to(none_bb);
                self.assign(dest, Rvalue::OptionNone { elem });
                self.terminate(Terminator::Goto(join));
                self.switch_to(join);
                Ok(Operand::Copy(dest))
            }
            // `o.into_iter()`: a vector of one, or an empty one.
            TExprKind::OptionMap { option, f } => self.lower_option_map(expr, option, f),
            TExprKind::OptionOr { this, other } => self.lower_option_or(expr, this, other),
            TExprKind::BoolThenSome { cond, value } => self.lower_bool_then_some(expr, cond, value),
            TExprKind::BoolThen { cond, f } => self.lower_bool_then(expr, cond, f),
            TExprKind::OptionAndThen { option, f } => self.lower_option_and_then(expr, option, f),
            TExprKind::OptionOkOr { option, err } => self.lower_option_ok_or(expr, option, err),
            TExprKind::OptionOkOrElse { option, closure } => self.lower_option_ok_or_else(expr, option, closure),
            TExprKind::ResultAndThen { value, f } => self.lower_result_and_then(expr, value, f),
            TExprKind::ResultUnwrapOrElse { value, f } => self.lower_result_unwrap_or_else(expr, value, f),
            TExprKind::ResultUnwrapOr { value, default } => self.lower_result_unwrap_or(expr, value, default),
            TExprKind::VecExtend { base, other } => {
                let lowered = self.lower_expr(other)?;
                let held = self.materialise(lowered, other.ty);
                self.emit(Statement::VecExtend { base: self.place(base), other: Place { local: held, projections: Vec::new() } });
                self.panics_at(expr.span);
                Ok(Operand::Unit)
            }
            TExprKind::VecSort { base, elem, cmp } => {
                self.emit(Statement::VecSort { base: self.place(base), elem: *elem, cmp: *cmp });
                Ok(Operand::Unit)
            }
            TExprKind::ResultMap { value, f } => self.lower_result_map(expr, value, f, false),
            TExprKind::ResultMapErr { value, f } => self.lower_result_map(expr, value, f, true),
            TExprKind::ResultInspectErr { value, f } => self.lower_result_inspect(expr, value, f),
            TExprKind::VecEq { left, right, stride, kind } => {
                let temp = self.temp(expr.ty);
                let left = self.place(left);
                let right = self.place(right);
                self.assign(temp, Rvalue::VecEq { left, right, stride: *stride, kind: *kind });
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecOrd { left, right, stride, kind, op } => {
                let temp = self.temp(expr.ty);
                let left = self.place(left);
                let right = self.place(right);
                self.assign(temp, Rvalue::VecOrd { left, right, stride: *stride, kind: *kind, op: *op });
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecJoin { base, sep, stride, .. } => {
                let place = self.place(base);
                let sep = self.lower_expr(sep)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::StrJoin { base: place, sep, stride: *stride });
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecJoinBy { base, sep, elem, borrow } => self.lower_str_join_by(base, sep, *elem, *borrow),
            TExprKind::StrReplace { base, from, to } => {
                let base = self.lower_expr(base)?;
                let from = self.lower_expr(from)?;
                let to = self.lower_expr(to)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::StrReplace { base, from, to });
                Ok(Operand::Copy(dest))
            }
            TExprKind::StrFind { base, pat, reverse } => {
                let base = self.lower_expr(base)?;
                let pat = self.lower_expr(pat)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::StrFind { base, pat, reverse: *reverse });
                Ok(Operand::Copy(dest))
            }
            TExprKind::StrAsciiCase { value, upper } => {
                let base = self.lower_expr(value)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::StrAsciiCase { base, upper: *upper });
                Ok(Operand::Copy(dest))
            }
            TExprKind::StrRepeat { value, count } => {
                let base = self.lower_expr(value)?;
                let count = self.lower_expr(count)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::StrRepeat { base, count });
                self.panics_at(expr.span);
                Ok(Operand::Copy(dest))
            }
            TExprKind::StrTrim { base: inner, mode } => {
                let value = self.lower_expr(inner)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::StrTrim { base: value, mode: *mode });
                Ok(Operand::Copy(dest))
            }
            TExprKind::StrTest { base, pat, kind } => {
                let base = self.lower_expr(base)?;
                let pat = self.lower_expr(pat)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::StrTest { base, pat, kind: *kind });
                Ok(Operand::Copy(dest))
            }
            TExprKind::StrTestBy { base, pred, kind } => {
                let base = self.lower_expr(base)?;
                let pred = self.lower_expr(pred)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::StrTestBy { base, pred, kind: *kind });
                Ok(Operand::Copy(dest))
            }
            TExprKind::CowIntoOwned(value) => {
                let value = self.lower_expr(value)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::CowIntoOwned(value));
                Ok(Operand::Copy(dest))
            }
            TExprKind::StrToString(inner) => {
                let value = self.lower_expr(inner)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::StrToString(value));
                Ok(Operand::Copy(dest))
            }
            TExprKind::FloatMethod { op, value } => {
                let value = self.lower_expr(value)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::FloatMethod { op: *op, value });
                Ok(Operand::Copy(dest))
            }
            TExprKind::FloatFromBits { value, float } => {
                let value = self.lower_expr(value)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::FloatFromBits { value, float: *float });
                Ok(Operand::Copy(dest))
            }
            TExprKind::CatchUnwind { f, ok, err } => self.lower_catch_unwind(expr, f, *ok, *err),
            TExprKind::BTreeNew { key, value, cmp } => {
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeNew { key: *key, value: *value, cmp: *cmp });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeInsert { map, key, value, .. } => {
                let key = self.lower_expr(key)?;
                let value = self.lower_expr(value)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeInsert { map: self.place(map), key, value });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeGet { map, key, mutable, .. } => {
                let key = self.lower_expr(key)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeGet { map: self.place(map), key, mutable: *mutable });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeContains { map, key, .. } => {
                let key = self.lower_expr(key)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeContains { map: self.place(map), key });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeRemove { map, key, .. } => {
                let key = self.lower_expr(key)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeRemove { map: self.place(map), key });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeLen(inner) => {
                let block = self.map_block_expr(inner)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeLen), args: vec![block] });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeEntryNew { map, key, .. } => {
                let key = self.lower_expr(key)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeEntryNew { map: self.place(map), key });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeOrInsert { entry, value } => {
                let entry = self.lower_expr(entry)?;
                let value = self.lower_expr(value)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeOrInsert { entry, value });
                Ok(Operand::Copy(dest))
            }
            // `e.or_insert_with(f)`: the closure is built before the branch — rustc
            // evaluates the argument value whether or not the key is there — and
            // called only on the absent arm, so a default that owns a buffer is
            // never built on a key the table already holds. The present arm gives
            // the entry's probe key back and reads the slot the table kept.
            TExprKind::BTreeOrInsertWith { entry, value, value_ty } => {
                let entry_ty = entry.ty;
                let entry = self.lower_expr(entry)?;
                let held = self.temp(entry_ty);
                self.assign(held, Rvalue::Use(entry));
                let callee = self.lower_expr(value)?;
                let callee_ty = value.ty;
                let callee_kind = self.callable_callee(callee, callee_ty)?;
                let present = self.temp(Ty::Bool);
                self.assign(present, Rvalue::BTreeEntryPresent { entry: Operand::Copy(held) });
                let present_bb = self.new_block();
                let absent_bb = self.new_block();
                let join = self.new_block();
                let dest = self.temp(expr.ty);
                self.terminate(Terminator::Switch { cond: Operand::Copy(present), then_bb: present_bb, else_bb: absent_bb });
                self.switch_to(present_bb);
                self.assign(dest, Rvalue::BTreeEntryIntoMut { entry: Operand::Copy(held) });
                self.terminate(Terminator::Goto(join));
                self.switch_to(absent_bb);
                let made = self.temp(*value_ty);
                self.assign(made, Rvalue::Call { callee: callee_kind, args: Vec::new() });
                self.assign(dest, Rvalue::BTreeOrInsert { entry: Operand::Copy(held), value: Operand::Copy(made) });
                self.terminate(Terminator::Goto(join));
                self.switch_to(join);
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeEntryIntoMut { entry } => {
                let entry = self.lower_expr(entry)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeEntryIntoMut { entry });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeEntryValue { entry, mutable } => {
                // `get`/`get_mut` read the entry through a borrow: the local keeps
                // its drop flag, so the probe key the entry owns is released when
                // the binding goes rather than being handed off as a move.
                let entry = match &entry.kind {
                    TExprKind::Local(local) => Operand::Copy(Local(*local)),
                    _ => self.lower_expr(entry)?,
                };
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeEntryValue { entry, mutable: *mutable });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeEntryInsert { entry, value } => {
                // `insert` borrows the entry mutably, so the local keeps its drop
                // flag and the probe key it owns is released when the entry goes.
                let entry = match &entry.kind {
                    TExprKind::Local(local) => Operand::Copy(Local(*local)),
                    _ => self.lower_expr(entry)?,
                };
                let value = self.lower_expr(value)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeEntryInsert { entry, value });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeEntryRemove { entry } => {
                let entry = self.lower_expr(entry)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeEntryRemove { entry });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeEntryRemoveEntry { entry } => {
                let entry = self.lower_expr(entry)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeEntryRemoveEntry { entry });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeIter { map, map_ty, .. }
            | TExprKind::BTreeSetIter { set: map, set_ty: map_ty }
            | TExprKind::BTreeSetRange { set: map, set_ty: map_ty, .. } => Ok(self.map_block(map, *map_ty)),
            TExprKind::BTreeSetInsert { set, elem, .. } => {
                let elem = self.lower_expr(elem)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeSetInsert { set: self.place(set), elem });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeSetContains { set, elem, .. } => {
                let elem = self.lower_expr(elem)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeSetContains { set: self.place(set), elem });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeSetRemove { set, elem, .. } => {
                let elem = self.lower_expr(elem)?;
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeSetRemove { set: self.place(set), elem });
                Ok(Operand::Copy(dest))
            }
            TExprKind::BTreeClear(set) => {
                let place = self.place(set);
                let unit = self.temp(Ty::Unit);
                self.assign(unit, Rvalue::BTreeClear(place));
                Ok(Operand::Unit)
            }
            TExprKind::BTreeAppend { map, other, .. } => {
                let map = self.place(map);
                let other = self.place(other);
                let unit = self.temp(Ty::Unit);
                self.assign(unit, Rvalue::BTreeAppend { map, other });
                Ok(Operand::Unit)
            }
            // `map.keys()` and its six siblings: the table's block, the front
            // cursor at zero and the back cursor at the length, which is the range
            // the walk covers. The three fields are the two cursors' whole state,
            // so the seven walks are one shape here.
            // An owning walk (`into_iter`, `into_values`) takes its entries out of
            // the table but does not take the table: the binding it was built from
            // still owns it and releases it where its scope ends, and the slots the
            // walk emptied are the zeros the runtime's take writes, so that release
            // gives back only what the walk never reached. A second owner here was a
            // second `free` — the walk's block and the map's are one block.
            TExprKind::BTreeWalkNew { map } => {
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::BTreeWalkNew { map: self.place(map) });
                Ok(Operand::Copy(dest))
            }
            // One entry a walk hands out: the key or the value at the cursor's
            // index, read where the table holds it or taken out of it.
            TExprKind::BTreeWalkEntry { walk, map_ty, index, column, take } => {
                let mut map_place = walk.clone();
                map_place.projections.push(busty_typeck::TProjection::Field(0));
                let block = self.map_block(&map_place, *map_ty);
                let index = self.lower_expr(index)?;
                let intrinsic = match (column, take) {
                    (busty_typeck::BTreeColumn::Key, false) => Intrinsic::BTreeKeyAt,
                    (busty_typeck::BTreeColumn::Value, false) => Intrinsic::BTreeValAt,
                    (busty_typeck::BTreeColumn::Key, true) => Intrinsic::BTreeKeyTake,
                    (busty_typeck::BTreeColumn::Value, true) => Intrinsic::BTreeValTake,
                };
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::Call { callee: Callee::Intrinsic(intrinsic), args: vec![block, index] });
                Ok(Operand::Copy(dest))
            }
            TExprKind::CowView { value } => {
                // `as_ref` and `{}`'s `Display` borrow the `Cow`: the borrowed
                // or owned half is read where it lives, not taken over. A bare
                // binding read through the whole-value (move) path cleared its
                // drop flag, so the guarded `Drop` at the end of its scope never
                // ran and a `Cow::Owned`'s buffer leaked. A place is read as
                // itself; anything else — a temporary `Cow` — is built and kept
                // alive until the statement ends so its view is valid.
                let operand = match &value.kind {
                    TExprKind::Local(local) => Operand::Copy(Local(*local)),
                    _ => self.lower_expr(value)?,
                };
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::CowView(operand));
                Ok(Operand::Copy(dest))
            }
            // `cow[..]` / `(**cow)[..]`: the view is built first and the range is
            // taken of it. The view is two words with nothing to release, so the
            // slot holding it needs no drop; a missing end is the view's length,
            // which is the same `Len` the place-based `SliceRange` reads.
            TExprKind::CowSliceRange { view, start, end, inclusive } => {
                let view = self.lower_expr(view)?;
                let slot = self.temp(Ty::Str);
                self.assign(slot, Rvalue::Use(view));
                let base = Place { local: slot, projections: Vec::new() };
                let start = match start {
                    Some(start) => self.lower_expr(start)?,
                    None => Operand::Int(0, Ty::Int(IntTy::Usize)),
                };
                let end = match end {
                    Some(end) => self.lower_expr(end)?,
                    None => {
                        let len = self.temp(Ty::Int(IntTy::Usize));
                        self.assign(len, Rvalue::Len(base.clone()));
                        Operand::Copy(len)
                    }
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::SliceRange { base, start, end, inclusive: *inclusive });
                self.panics_at(expr.span);
                Ok(Operand::Copy(temp))
            }
            TExprKind::OptionIntoIter { option } => {
                let value = self.lower_expr(option)?;
                let held = self.temp(option.ty);
                self.assign(held, Rvalue::Use(value));
                let payload_ty = match option.ty {
                    Ty::Option { elem } => elem.ty(self.store),
                    Ty::OptRef { elem, mutable, raw } => Ty::optref_payload(elem, mutable, raw),
                    _ => return Err(()),
                };
                let Ty::Vec { elem } = expr.ty else { return Err(()) };
                let dest = self.temp(expr.ty);
                self.assign(dest, Rvalue::VecNew { elem });
                let some_bb = self.new_block();
                let join = self.new_block();
                let tag = self.temp(Ty::Bool);
                self.assign(tag, Rvalue::OptionTag { value: Place::of(held), negated: false });
                self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: some_bb, else_bb: join });
                self.switch_to(some_bb);
                let payload = self.temp(payload_ty);
                self.assign(payload, Rvalue::OptionPayload(Place::of(held)));
                self.emit(Statement::Push { base: Place { local: dest, projections: Vec::new() }, value: Operand::Copy(payload) });
                self.terminate(Terminator::Goto(join));
                self.switch_to(join);
                Ok(Operand::Copy(dest))
            }
            // `a.chain(b)`: one vector holding `a`'s elements and then `b`'s. Both
            // are consumed — the elements are read out by index, which is the copy
            // a by-value `for` makes, and the buffers go back without element glue.
            TExprKind::VecLit { elem, items, repeat } => {
                let dest = self.temp(expr.ty);
                let count = match repeat {
                    Some(count) => self.lower_expr(count)?,
                    None => Operand::Int(items.len() as i128, Ty::Int(IntTy::Usize)),
                };
                self.assign(dest, Rvalue::VecWithCapacity { elem: *elem, cap: count });
                self.panics_at(expr.span);
                if let Some(value) = items.first() {
                    if repeat.is_some() {
                        // `vec![x; n]`: the one value, copied `n` times. The
                        // count is read back from the vector's own capacity.
                        let inner = self.lower_expr(value)?;
                        let cap_slot = self.temp(Ty::Int(IntTy::Usize));
                        self.assign(cap_slot, Rvalue::Capacity(Place { local: dest, projections: Vec::new() }));
                        let head = self.new_block();
                        let body_bb = self.new_block();
                        let exit = self.new_block();
                        let index = self.temp(Ty::Int(IntTy::Usize));
                        self.assign(index, Rvalue::Use(Operand::Int(0, Ty::Int(IntTy::Usize))));
                        self.terminate(Terminator::Goto(head));
                        self.switch_to(head);
                        let more = self.temp(Ty::Bool);
                        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(cap_slot)));
                        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body_bb, else_bb: exit });
                        self.switch_to(body_bb);
                        self.emit(Statement::Push { base: Place { local: dest, projections: Vec::new() }, value: inner });
                        self.panics_at(expr.span);
                        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, Ty::Int(IntTy::Usize))));
                        self.terminate(Terminator::Goto(head));
                        self.switch_to(exit);
                    } else {
                        for item in items {
                            let value = self.lower_expr(item)?;
                            self.emit(Statement::Push { base: Place { local: dest, projections: Vec::new() }, value });
                            self.panics_at(expr.span);
                        }
                    }
                }
                Ok(Operand::Copy(dest))
            }
            TExprKind::VecChain { first, second } => self.lower_vec_chain(expr, first, second),
            // `text.lines()`: the walked text and a cursor at 0, the pair
            // `Lines::next` steps through the `'\n'`-terminated segments.
            TExprKind::StrLines { value } => {
                let text = self.lower_expr(value)?;
                let text = self.materialise(text, value.ty);
                let dest = self.temp(expr.ty);
                let at = Operand::Int(0, Ty::Int(IntTy::Usize));
                self.assign(dest, Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(text), at] });
                Ok(Operand::Copy(dest))
            }
            TExprKind::StrSplit { value, sep } => {
                let text = self.lower_expr(value)?;
                let separator = self.lower_expr(sep)?;
                let text = self.materialise(text, value.ty);
                let separator = self.materialise(separator, sep.ty);
                let dest = self.temp(expr.ty);
                let at = Operand::Int(0, Ty::Int(IntTy::Usize));
                self.assign(
                    dest,
                    Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(text), at, Operand::Copy(separator)] },
                );
                Ok(Operand::Copy(dest))
            }
            TExprKind::StrSplitBy { value, pred } => {
                // The predicate was checked as a non-capturing closure coerced
                // to a function pointer, so the third word is its shim's
                // address alone — the environment a capturing closure would
                // need has nowhere to go in the iterator.
                let text = self.lower_expr(value)?;
                let pred_fn = self.lower_expr(pred)?;
                let text = self.materialise(text, value.ty);
                let pred_fn = self.materialise(pred_fn, pred.ty);
                let dest = self.temp(expr.ty);
                let at = Operand::Int(0, Ty::Int(IntTy::Usize));
                self.assign(
                    dest,
                    Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(text), at, Operand::Copy(pred_fn)] },
                );
                Ok(Operand::Copy(dest))
            }
            TExprKind::StrParse { value, .. } => {
                let Some(prelude) = self.store.prelude else { return Err(()) };
                let text = self.lower_expr(value)?;
                let Some((template, args)) = self.res.decompose(expr.ty) else { return Err(()) };
                let Some((payload, error)) = (template == prelude.result && args.len() == 2).then(|| (args[0], args[1])) else {
                    return Err(());
                };
                let Ty::Int(int) = payload else { return Err(()) };
                // The bounds the digits are checked against, at this type's own
                // width: the largest value it holds over ten, and the digit that
                // value may still end in. They are magnitudes, computed in `u128`
                // and passed as bit patterns, because the routine compares them
                // unsigned: `i128::MIN`'s magnitude is 2^127, and `u64::MAX` has no
                // room for the whole limit, which is why the check is in two parts.
                let (biggest, smallest) = match int {
                    IntTy::I128 => (i128::MAX as u128, 1u128 << 127),
                    IntTy::U128 => (u128::MAX, 0),
                    _ => match int.signed() {
                        true => (((1i128 << (int.bits() - 1)) - 1) as u128, 1u128 << (int.bits() - 1)),
                        false => (((1i128 << int.bits()) - 1) as u128, 0),
                    },
                };
                let word = |value: u128| Operand::Int(value as i128, Ty::Int(int));
                let args = vec![
                    text,
                    word(u128::from(int.signed())),
                    word(biggest / 10),
                    word(biggest % 10),
                    word(smallest / 10),
                    word(smallest % 10),
                ];
                self.lower_parse(expr.ty, payload, error, prelude, args)
            }
            TExprKind::TryOption { operand } => self.lower_try_option(expr, operand),
            TExprKind::Ok { value } => self.lower_result_ok(expr, value),
            TExprKind::OptionUnwrap { value } => self.lower_option_unwrap(expr, value, None),
            TExprKind::OptionExpect { value, message } => self.lower_option_unwrap(expr, value, Some(message)),
            TExprKind::OptionUnwrapUnchecked { value } => self.lower_option_unwrap_unchecked(expr, value),
            TExprKind::ResultUnwrapUnchecked { value } => self.lower_result_unwrap_unchecked(expr, value),
            TExprKind::OptionEq { left, right, negated } => self.lower_option_eq(expr, left, right, *negated),
            TExprKind::OptionPayloadEq { left, right, callee, negated, .. } => {
                self.lower_option_payload_eq(expr, left, right, *callee, *negated)
            }
            TExprKind::OptionTuplePayloadEq { left, right, members, negated } => {
                self.lower_option_tuple_payload_eq(expr, left, right, members, *negated)
            }
            TExprKind::OptionTextPayloadEq { left, right, negated } => {
                self.lower_option_text_payload_eq(expr, left, right, *negated)
            }
            TExprKind::ResultEq { left, right, negated } => self.lower_result_eq(expr, left, right, *negated),
            TExprKind::OptionOrd { left, right, op } => self.lower_option_ord(expr, left, right, *op),
            TExprKind::FnItem(def) => Ok(Operand::FnAddr(*def)),
            // A closure value is two words: its shim's address and the environment.
            // The environment is a local of its own — an ordinary struct the ADT
            // layout already describes — so each capture is a store into a field and
            // a borrowed capture stores the address of the place it names.
            TExprKind::Closure { id, captures } => {
                let (env, captured) = match self.store.closures.get(*id as usize) {
                    Some(row) => (row.env, row.captures.clone()),
                    None => return Err(()),
                };
                let env_local = match captures.is_empty() {
                    true => None,
                    false => {
                        let local = self.temp(Ty::Adt(env));
                        for (index, init) in captures.iter().enumerate() {
                            let Some(capture) = captured.get(index).copied() else { return Err(()) };
                            let field = Projection::Field(index as u32);
                            let place = Place { local, projections: vec![field] };
                            // The place the value is read from: the local itself, or
                            // — inside a closure — a field of the environment it was
                            // handed, which is what `projections` names.
                            let source = self.place(&TPlace { local: init.local, projections: init.projections.clone() });
                            if init.by_ref {
                                let Some(pointee) = self.store.pointees.iter().position(|ty| *ty == capture.ty) else {
                                    return Err(());
                                };
                                let address = self.temp(Ty::Ptr(pointee as u32));
                                self.assign(address, Rvalue::Borrow(source));
                                self.emit(Statement::Store { place, value: Operand::Copy(address) });
                            } else {
                                let value = self.temp(capture.ty);
                                self.assign(value, Rvalue::Read(source.clone()));
                                self.emit(Statement::Store { place, value: Operand::Copy(value) });
                                // A by-value capture *takes* the value only when it is
                                // not `Copy`: the closure's environment owns a moving
                                // capture from here, exactly as a `move` out of the
                                // binding would, so the slot it came from is cut, or the
                                // binding and the environment both owned one buffer —
                                // the binding's own release freed it under the
                                // environment, and a closure body that moved the capture
                                // out again freed it a third time (`let t = s;` printed
                                // its string and aborted with `free(): double free
                                // detected in tcache 2`). A `Copy` capture is a copy:
                                // the binding keeps its value and the program may still
                                // read it, so cutting the place would zero a live local.
                                if !self.res.is_copy(self.store, capture.ty) {
                                    if source.projections.is_empty() {
                                        self.set_flag(source.local, false);
                                    }
                                    self.emit(Statement::Inert(source));
                                }
                            }
                        }
                        // The environment holds what the captures took, so it is
                        // that value's owner from here on and has to be released:
                        // the capture cut the binding it came from, so no other
                        // place would free it, and a body that moved the capture
                        // out again owns only what it moved into. The closure
                        // value is `{ shim, environment }` and nothing nameable
                        // here can outlive the body that wrote it — a closure type
                        // is no crate's to spell — so the environment lives to the
                        // end of this frame, which is also where every `return`,
                        // `break` and `continue` out of it runs the drop.
                        self.set_flag(local, true);
                        if let Some(scope) = self.scopes.first_mut() {
                            scope.locals.push(local);
                        }
                        Some(local)
                    }
                };
                let value = self.temp(expr.ty);
                self.assign(value, Rvalue::Closure { id: *id, env: env_local });
                Ok(Operand::Copy(value))
            }
            // A function item is already an address; a non-capturing closure is the
            // first word of its pair.
            TExprKind::CoerceFnPtr(inner) => match inner.ty {
                Ty::FnItem(def) => Ok(Operand::FnAddr(def)),
                _ => {
                    let value = self.lower_expr(inner)?;
                    let temp = self.temp(expr.ty);
                    self.assign(temp, Rvalue::ClosureFnPtr(value));
                    Ok(Operand::Copy(temp))
                }
            },
            // The value moves out of the box: the new binding owns it, and the
            // allocation is released without the pointee's glue.
            TExprKind::BoxTake { place } => {
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Read(self.place(place)));
                let mut box_place = self.place(place);
                box_place.projections.pop();
                let box_local = box_place.local.0 as usize;
                self.emit(Statement::FreeBox(box_place.clone()));
                if box_place.projections.is_empty() {
                    // The box is released here, so the scope end must not drop it.
                    self.set_flag(Local(box_local as u32), false);
                } else {
                    // The box sits in storage this frame still owns and releases —
                    // a field of a value, or another box's pointee — so the slot
                    // says it no longer owns the allocation freed above. Without
                    // the cut the parent's glue would free the same block twice;
                    // a sibling field is untouched and still drops as it should.
                    self.emit(Statement::Inert(box_place));
                }
                Ok(Operand::Copy(temp))
            }
            // `Box::from(&str)`: one block holding a copy of the text's bytes, and
            // the pair — address beside byte length — that owns it. The same
            // allocation the boxed slice makes: the rvalue reads the two-word view
            // and lands in the two-word box, and only the element width it copies
            // by differs.
            TExprKind::BoxStrFrom(inner) => {
                let value = self.lower_expr(inner)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::BoxSliceFrom(value));
                Ok(Operand::Copy(temp))
            }
            // `Box::from(&[T])`: one block holding a copy of the borrowed slice's
            // elements, and the pair — address beside count — that owns it.
            TExprKind::BoxSliceFrom(inner) => {
                let value = self.lower_expr(inner)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::BoxSliceFrom(value));
                Ok(Operand::Copy(temp))
            }
            // `slice.to_vec()`: the block, its length and that length again as
            // the capacity — the three words a `Vec<T>` is, over a block of its
            // own.
            TExprKind::VecFromSlice(inner) => {
                let value = self.lower_expr(inner)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::VecFromSlice(value));
                Ok(Operand::Copy(temp))
            }
            // `CString::into_boxed_c_str`: the payload's block beside its length
            // plus one, taken out of the `CString`'s own words.
            TExprKind::CStrBox { place } => {
                let place = self.place(place);
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::CStrBox(place));
                Ok(Operand::Copy(temp))
            }
            // `String::into_boxed_str`: the buffer's address beside its live
            // length, taken out of the `String`'s own words, which are emptied in
            // the same step.
            TExprKind::StrBox { place } => {
                let place = self.place(place);
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::StrBox(place));
                Ok(Operand::Copy(temp))
            }
            TExprKind::VecBox { place } => {
                let place = self.place(place);
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::VecBox(place));
                Ok(Operand::Copy(temp))
            }
            // `String::into_bytes`: the string's three words, read as the
            // `Vec<u8>` they already are.
            TExprKind::StrIntoBytes { place } => {
                let place = self.place(place);
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::StrIntoBytes(place));
                Ok(Operand::Copy(temp))
            }
            // `&CString` where a `&CStr` is wanted: the payload's block beside its
            // length plus the terminator, read off a `CString` that keeps its
            // vector.
            TExprKind::CStrRef { place } => {
                let place = self.place(place);
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::CStrRef(place));
                Ok(Operand::Copy(temp))
            }
            // `CStr::to_bytes`: the pair's address beside a length one short of
            // it, as the slice it is read through.
            TExprKind::CStrBytes { place } => {
                let place = self.place(place);
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::CStrBytes(place));
                Ok(Operand::Copy(temp))
            }
            // `Box::new(value)`: one allocation holding a copy of the value, and
            // the address of it is what the box is.
            // A text view retyped: `&str`, `&OsStr` and `&[u8]` are one shape — an
            // address beside a length over the same bytes — so the answer is the
            // same two words under the type the position wanted. Nothing is
            // allocated, copied or released, and no ownership moves.
            TExprKind::TextView(inner) => {
                let value = self.lower_expr(inner)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Use(value));
                Ok(Operand::Copy(temp))
            }
            TExprKind::BoxNew(inner) => {
                let value = self.lower_expr(inner)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Heap(value));
                Ok(Operand::Copy(temp))
            }
            // `Box::leak` / `into_raw` / `from_raw`: the box's address as the value
            // the caller asked for. The word is already right, so this is a copy;
            // what is not copied is the ownership. A box the expression named in a
            // binding is moved out of — its flag says it holds nothing, so the
            // scope end frees no block, and the address outlives the binding.
            TExprKind::BoxRetype(inner) => {
                let value = self.lower_expr(inner)?;
                if let Some(place) = self.place_of_expr(inner) {
                    if place.projections.is_empty() {
                        self.set_flag(place.local, false);
                    }
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Use(value));
                Ok(Operand::Copy(temp))
            }
            // `Box<[T; N]>` where a `Box<[T]>` was wanted: the address the box
            // holds beside the length the array's type fixed. The block does not
            // move and is not copied — the pair owns it from here, so a binding the
            // expression named gives its box up exactly as `into_raw`'s does.
            TExprKind::BoxUnsize { value: inner, len } => {
                let value = self.lower_expr(inner)?;
                if let Some(place) = self.place_of_expr(inner) {
                    if place.projections.is_empty() {
                        self.set_flag(place.local, false);
                    }
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::BoxUnsize { value, len: *len });
                Ok(Operand::Copy(temp))
            }
            // The object's second word is the table the coercion chose in the
            // checker: the value is one word already, and building the pair moves
            // nothing the value owns.
            TExprKind::MakeDyn { value, vtable, trait_def: _ } => {
                let value = self.lower_expr(value)?;
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::MakeDyn { value, vtable: *vtable });
                Ok(Operand::Copy(temp))
            }
            // A dispatch: the receiver's own two words go as the first argument and
            // the backend loads the slot out of the table they name.
            TExprKind::DynCall { receiver, slot, args, sig, .. } => {
                let (receiver, owned_temp) = self.lower_dyn_receiver(receiver)?;
                let mut operands = Vec::with_capacity(args.len() + 1);
                operands.push(receiver);
                for arg in args {
                    operands.push(self.lower_expr(arg)?);
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Vtable { slot: *slot, sig: *sig }, args: operands });
                // The receiver was a `Box<dyn Trait>` nothing else names: its
                // allocation is this statement's to release, at the statement's
                // end, once the dispatch has returned.
                if let Some(local) = owned_temp {
                    self.defer_temp_drop(local);
                }
                Ok(Operand::Copy(temp))
            }
            TExprKind::CallValue { callee, args } => {
                let callee_ty = callee.ty;
                let mut operands = Vec::with_capacity(args.len());
                for arg in args {
                    operands.push(self.lower_expr(arg)?);
                }
                let value = self.lower_expr(callee)?;
                // An operand that *is* a function's own address is that function:
                // the coercion from the item to a pointer moved no byte, so the
                // call is the direct one — and the direct one is the shape a
                // `static` holding a function's address reads as.
                let callee = match (callee_ty, &value) {
                    (_, Operand::FnAddr(def)) => Callee::Func(*def),
                    (Ty::FnItem(def), _) => Callee::Func(def),
                    (Ty::FnPtr(_), _) => Callee::Ptr(value),
                    (Ty::Closure(_), _) => Callee::Closure(value),
                    (Ty::Param(_), _) => Callee::Closure(value),
                    _ => return Err(()),
                };
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee, args: operands });
                Ok(Operand::Copy(temp))
            }
            // A union's one field is written into the slot's bytes at offset 0:
            // the temporary is the union, and the store walks the same field
            // projection a read of it would. Nothing is written to the other
            // fields, which is what a union means.
            TExprKind::UnionLit { field, value, .. } => {
                let value = self.lower_expr(value)?;
                let temp = self.temp(expr.ty);
                self.emit(Statement::Store { place: Place { local: temp, projections: vec![Projection::Field(*field)] }, value });
                Ok(Operand::Copy(temp))
            }
            TExprKind::Struct { variant, fields, .. } => {
                let mut operands = Vec::with_capacity(fields.len());
                for field in fields {
                    operands.push(self.lower_expr(field)?);
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Aggregate { variant: *variant, fields: operands });
                Ok(Operand::Copy(temp))
            }
            TExprKind::MethodCall { callee, inst, receiver, autoref, args } => {
                let callee = self.res.instantiation_in(*callee, inst).unwrap_or(*callee);
                let autoref = match receiver.ty {
                    Ty::ParamRef { .. } | Ty::Ref { .. } | Ty::AppRef { .. } | Ty::PrimRef { .. } | Ty::RefTo { .. }
                        if *autoref == Some(true) =>
                    {
                        None
                    }
                    _ => *autoref,
                };
                let (operands, borrowed_temp, borrowed_ty) = self.lower_call_operands(receiver, autoref, args, Some(callee))?;
                if let Some(intrinsic) = self.store.intrinsic(callee) {
                    return self.lower_intrinsic(intrinsic, expr.ty, operands);
                }
                let temp = self.temp(expr.ty);
                self.assign(temp, Rvalue::Call { callee: Callee::Func(callee), args: operands });
                self.release_borrowed(borrowed_temp, borrowed_ty);
                Ok(Operand::Copy(temp))
            }
            // A method a **declared bound** promises: the callee is a row in the
            // bound trait's table and not a body any `impl` emitted, so nothing
            // here names a function. The receiver's own type is the whole record
            // of which type the call dispatches at, and the instantiation this
            // body is finally compiled at resolves the row to that type's impl —
            // which is what [`Callee::Bound`] carries and `carry::instantiate`
            // answers. The receiver is borrowed from the declaration's own
            // `self`, because this kind carries no `autoref` of its own.
            TExprKind::BoundAssocCall { trait_def, slot, self_ty, args, .. } => {
                let mut operands = Vec::with_capacity(args.len());
                for arg in args {
                    operands.push(self.lower_expr(arg)?);
                }
                let temp = self.temp(expr.ty);
                let callee = Callee::Bound { trait_def: *trait_def, slot: *slot, self_ty: *self_ty };
                self.assign(temp, Rvalue::Call { callee, args: operands });
                Ok(Operand::Copy(temp))
            }
            TExprKind::BoundCall { receiver, trait_def, slot, args, .. } => {
                let Some(kind) = self.res.trait_method(*trait_def, *slot).and_then(|method| method.receiver) else {
                    return Err(());
                };
                // A `&Self` / `&mut Self` parameter is already the pointer the
                // method's own reference receiver wants; borrowing it again would
                // make a pointer to the pointer and dispatch at `&Self` rather
                // than `Self`.
                let (autoref, self_ty) = match receiver.ty {
                    Ty::ParamRef { index, .. } if !matches!(kind, busty_syntax::ReceiverKind::Value) => (None, Ty::Param(index)),
                    Ty::RefTo { pointee, mutable: true }
                        if !matches!(kind, busty_syntax::ReceiverKind::Value)
                            && matches!(self.store.pointee_of(pointee), Some(Ty::Param(_))) =>
                    {
                        let Some(Ty::Param(index)) = self.store.pointee_of(pointee) else { unreachable!() };
                        (None, Ty::Param(index))
                    }
                    other => (
                        match kind {
                            busty_syntax::ReceiverKind::Value => None,
                            busty_syntax::ReceiverKind::Ref => Some(false),
                            busty_syntax::ReceiverKind::MutRef => Some(true),
                        },
                        other,
                    ),
                };
                let (operands, borrowed_temp, borrowed_ty) = self.lower_call_operands(receiver, autoref, args, None)?;
                let temp = self.temp(expr.ty);
                let callee = Callee::Bound { trait_def: *trait_def, slot: *slot, self_ty };
                self.assign(temp, Rvalue::Call { callee, args: operands });
                self.release_borrowed(borrowed_temp, borrowed_ty);
                Ok(Operand::Copy(temp))
            }
            TExprKind::Match { scrutinee, arms } => self.lower_match(expr, scrutinee, arms),
            TExprKind::Intrinsic { id, receiver, args } => {
                let mut operands = Vec::with_capacity(args.len() + usize::from(receiver.is_some()));
                if let Some(receiver) = receiver {
                    operands.push(self.lower_expr(receiver)?);
                }
                for arg in args {
                    operands.push(self.lower_expr(arg)?);
                }
                let callee = Callee::Intrinsic(*id);
                // `c.encode_utf8(dst)` asks the buffer's length against the
                // scalar's width, and a buffer too short is rustc's panic: the one
                // leaf here that can end the process.
                let guarded = *id == Intrinsic::CharEncodeUtf8;
                if expr.ty == Ty::Unit {
                    let temp = self.temp(Ty::Unit);
                    self.assign(temp, Rvalue::Call { callee, args: operands });
                    if guarded {
                        self.panics_at(expr.span);
                    }
                    Ok(Operand::Unit)
                } else {
                    let temp = self.temp(expr.ty);
                    self.assign(temp, Rvalue::Call { callee, args: operands });
                    if guarded {
                        self.panics_at(expr.span);
                    }
                    Ok(Operand::Copy(temp))
                }
            }
            TExprKind::Fmt { target, parts } => self.lower_fmt(expr, target, parts),
            // The message goes in the body's string table, and the block ends: a
            // panic does not come back, so what follows it in the source is not
            // part of this block's flow.
            TExprKind::Panic { message } => {
                let index = self.mir.literals.len() as u32;
                self.mir.literals.push(Literal::text(message));
                let temp = self.temp(Ty::Unit);
                self.assign(temp, Rvalue::Call { callee: Callee::Panic(index), args: Vec::new() });
                self.panics_at(expr.span);
                self.terminate(Terminator::Unreachable);
                Ok(Operand::Unit)
            }
            TExprKind::If { cond, then, otherwise } => {
                let cond = self.lower_expr(cond)?;
                let then_bb = self.new_block();
                let else_bb = self.new_block();
                let join_bb = self.new_block();
                self.terminate(Terminator::Switch { cond, then_bb, else_bb });
                let dest = self.temp(expr.ty);

                self.switch_to(then_bb);
                let then_value = self.lower_block(then, None)?;
                if self.open {
                    let value = self.block_value(then_value);
                    self.assign(dest, Rvalue::Use(value));
                    self.terminate(Terminator::Goto(join_bb));
                }

                self.switch_to(else_bb);
                match otherwise {
                    None => {
                        self.assign(dest, Rvalue::Use(Operand::Unit));
                        self.terminate(Terminator::Goto(join_bb));
                    }
                    Some(branch) => {
                        let value = self.lower_expr(branch)?;
                        if self.open {
                            self.assign(dest, Rvalue::Use(value));
                            self.terminate(Terminator::Goto(join_bb));
                        }
                    }
                }

                self.switch_to(join_bb);
                Ok(Operand::Copy(dest))
            }
            TExprKind::While { label, cond, body } => {
                let head = self.new_block();
                let body_bb = self.new_block();
                let exit = self.new_block();
                // Temporaries the loop itself builds — the condition's — are this
                // turn's, and go before this turn's body reads anything.
                let temps = self.temps.len();
                self.terminate(Terminator::Goto(head));
                self.switch_to(head);
                let cond = self.lower_expr(cond)?;
                self.flush_temps_since(temps);
                self.terminate(Terminator::Switch { cond, then_bb: body_bb, else_bb: exit });
                self.switch_to(body_bb);
                self.loops.push(LoopTarget { label: label.clone(), head, exit, depth: self.scopes.len() });
                self.lower_block(body, None)?;
                self.loops.pop();
                if self.open {
                    self.flush_temps_since(temps);
                    self.terminate(Terminator::Goto(head));
                }
                self.switch_to(exit);
                Ok(Operand::Unit)
            }
            TExprKind::Loop { label, body } => {
                let head = self.new_block();
                let exit = self.new_block();
                let temps = self.temps.len();
                self.terminate(Terminator::Goto(head));
                self.switch_to(head);
                self.loops.push(LoopTarget { label: label.clone(), head, exit, depth: self.scopes.len() });
                self.lower_block(body, None)?;
                self.loops.pop();
                if self.open {
                    // A loop body runs more than once: the temporaries its tail
                    // expression built are this turn's.
                    self.flush_temps_since(temps);
                    self.terminate(Terminator::Goto(head));
                }
                self.switch_to(exit);
                Ok(Operand::Unit)
            }
            TExprKind::Block(block) => {
                let value = self.lower_block(block, None)?;
                Ok(self.block_value(value))
            }
            TExprKind::Return(value) => {
                let value = match value {
                    None => None,
                    // A returned vector leaves its binding empty, so the frame's
                    // own drop does not free the buffer the caller now owns.
                    Some(value) => match self.owner_place(value)? {
                        Some(from) => {
                            let temp = self.temp(value.ty);
                            self.emit(Statement::MoveVec { from, to: temp });
                            Some(Operand::Copy(temp))
                        }
                        None => Some(self.lower_expr(value)?),
                    },
                };
                // A returned value is moved out, not dropped: it belongs to the
                // caller now. Everything else in the function is dropped here,
                // the statement's temporaries before the scopes that hold them.
                self.exit_temps();
                self.drop_down_to(0);
                self.terminate(Terminator::Return(value));
                Ok(Operand::Unit)
            }
            TExprKind::Break { label } => {
                let Some((depth, _, exit)) = self.loop_target(label.as_deref()) else { return Err(()) };
                self.exit_temps();
                self.drop_down_to(depth);
                self.terminate(Terminator::Goto(exit));
                Ok(Operand::Unit)
            }
            TExprKind::Continue { label } => {
                let Some((depth, head, _)) = self.loop_target(label.as_deref()) else { return Err(()) };
                self.exit_temps();
                self.drop_down_to(depth);
                self.terminate(Terminator::Goto(head));
                Ok(Operand::Unit)
            }
        }
    }

    /// Where a `break` or a `continue` goes: the innermost loop when the jump
    /// names no label, and otherwise the nearest enclosing loop carrying that
    /// name. The check has already refused a name no loop has, so `None` here is
    /// this compiler's own inconsistency: the body refuses rather than jumping to
    /// a loop the program did not name, which would be a wrong answer that still
    /// compiles.
    fn loop_target(&self, label: Option<&str>) -> Option<(usize, Bb, Bb)> {
        let target = match label {
            None => self.loops.last(),
            Some(name) => self.loops.iter().rev().find(|target| target.label.as_deref() == Some(name)),
        }?;
        Some((target.depth, target.head, target.exit))
    }

    /// `for i in start..end`. The binding is a copy of the counter, written at the
    /// head of each iteration: rustc binds each turn's value afresh, so a body that
    /// assigns its loop variable must not steer the loop. The counter is the loop's
    /// own local, the end is evaluated once, and `continue` walks to the step block
    /// so it still increments.
    ///
    /// An inclusive range stops at its end rather than stepping past it: `255u8`
    /// incremented is `0`, and `0 <= 255` would run the loop forever.
    fn lower_for_range(&mut self, var: busty_typeck::LocalId, start: &TExpr, end: &TExpr, inclusive: bool, reversed: bool, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        let start_value = self.lower_expr(start)?;
        let end_value = self.lower_expr(end)?;
        let ty = start.ty;
        let counter = self.temp(ty);
        let end_local = self.temp(end.ty);
        self.assign(end_local, Rvalue::Use(end_value));
        let start_local = self.temp(start.ty);
        self.assign(start_local, Rvalue::Use(start_value));
        if reversed {
            // The counter starts at the range's last value: `end` itself for
            // an inclusive range, `end - 1` otherwise. An empty range is
            // settled by the head test below before the counter is read, so
            // the borrow of `end - 1` at the type's minimum never runs.
            let last = match inclusive {
                true => Operand::Copy(end_local),
                false => {
                    let before = self.temp(ty);
                    self.assign(before, Rvalue::Binary(BinOp::Sub, Operand::Copy(end_local), Operand::Int(1, ty)));
                    Operand::Copy(before)
                }
            };
            self.assign(counter, Rvalue::Use(last));
        } else {
            self.assign(counter, Rvalue::Use(Operand::Copy(start_local)));
        }
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let cond = self.temp(Ty::Bool);
        if reversed {
            // `counter >= start`, and the range must have had a first value
            // before the counter's own test means anything (`end - 1` of an
            // empty range wraps past `start`). Two tests in sequence, because
            // `&&` is control flow in this build, never a binary op.
            let nonempty_op = match inclusive {
                true => BinOp::Le,
                false => BinOp::Lt,
            };
            let nonempty = self.temp(Ty::Bool);
            self.assign(nonempty, Rvalue::Binary(nonempty_op, Operand::Copy(start_local), Operand::Copy(end_local)));
            let in_range_bb = self.new_block();
            self.terminate(Terminator::Switch { cond: Operand::Copy(nonempty), then_bb: in_range_bb, else_bb: exit });
            self.switch_to(in_range_bb);
            let in_range = self.temp(Ty::Bool);
            self.assign(in_range, Rvalue::Binary(BinOp::Ge, Operand::Copy(counter), Operand::Copy(start_local)));
            self.terminate(Terminator::Switch { cond: Operand::Copy(in_range), then_bb: body_bb, else_bb: exit });
        } else {
            let op = match inclusive {
                true => BinOp::Le,
                false => BinOp::Lt,
            };
            self.assign(cond, Rvalue::Binary(op, Operand::Copy(counter), Operand::Copy(end_local)));
            self.terminate(Terminator::Switch { cond: Operand::Copy(cond), then_bb: body_bb, else_bb: exit });
        }
        self.switch_to(body_bb);
        // The binding is this turn's value, not the counter: `i = 100` in the body
        // writes the binding, as rustc's does.
        self.assign(Local(var), Rvalue::Use(Operand::Copy(counter)));
        // A loop body runs more than once: the temporaries its tail expression
        // built are this turn's, and go before the next turn begins.
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        if reversed {
            // At the start there is nothing left to count down to, and stepping
            // past it could wrap.
            let at_start = self.temp(Ty::Bool);
            self.assign(at_start, Rvalue::Binary(BinOp::Eq, Operand::Copy(counter), Operand::Copy(start_local)));
            let advance = self.new_block();
            self.terminate(Terminator::Switch { cond: Operand::Copy(at_start), then_bb: exit, else_bb: advance });
            self.switch_to(advance);
            self.assign(counter, Rvalue::Binary(BinOp::Sub, Operand::Copy(counter), Operand::Int(1, ty)));
        } else {
            match inclusive {
                // At the end there is nothing left to count, and stepping past it could
                // wrap.
                true => {
                    let at_end = self.temp(Ty::Bool);
                    self.assign(at_end, Rvalue::Binary(BinOp::Eq, Operand::Copy(counter), Operand::Copy(end_local)));
                    let advance = self.new_block();
                    self.terminate(Terminator::Switch { cond: Operand::Copy(at_end), then_bb: exit, else_bb: advance });
                    self.switch_to(advance);
                }
                false => {}
            }
            self.assign(counter, Rvalue::Binary(BinOp::Add, Operand::Copy(counter), Operand::Int(1, ty)));
        }
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        Ok(Operand::Unit)
    }

    /// A copy of an operand's value in a local of its own, so a place can name it.
    fn materialise(&mut self, value: Operand, ty: Ty) -> Local {
        match value {
            Operand::Copy(local) => local,
            other => {
                let temp = self.temp(ty);
                self.assign(temp, Rvalue::Use(other));
                temp
            }
        }
    }

    /// `&place`, as an operand of a reference to `def`.
    fn borrow_local(&mut self, local: Local, def: DefId, mutable: bool) -> Operand {
        let temp = self.temp(Ty::Ref { def, mutable });
        self.assign(temp, Rvalue::Borrow(Place { local, projections: Vec::new() }));
        Operand::Copy(temp)
    }

    /// A string literal's place, for a routine that takes the bytes rather than
    /// the value: the two words of the constant go into a local first.
    fn str_place(&mut self, operand: Operand) -> Local {
        self.materialise(operand, Ty::Str)
    }

    /// The LLVM struct slot of a variant's first payload field, from the layout
    /// registration fixed. A `Result` payload is read through it, so the index
    /// here and the index the backend writes come from one table.
    /// The type of a `Result`'s `Err` payload for the operand of a `?`: the
    /// generic `Result`'s second argument, or a nominal result's own field.
    fn operand_error_ty(&mut self, ty: Ty, err: u32) -> Result<Ty, ()> {
        if let Some((_, args)) = self.res.decompose(ty) {
            if let Some(error) = args.get(1) {
                return Ok(*error);
            }
        }
        let Ty::Adt(def) = ty else { return Err(()) };
        self.res
            .adt(def)
            .and_then(|adt| adt.variants.get(err as usize))
            .and_then(|variant| variant.fields.first())
            .map(|field| field.ty)
            .ok_or(())
    }

    fn payload_slot(&self, ty: Ty, variant: u32) -> Result<u32, ()> {
        // An application (`Result<i64, _>` before finalisation) names its
        // layout through its template, exactly as `decompose` reads it.
        let ty = match ty {
            Ty::App(app) => match self.res.decompose(Ty::App(app)) {
                Some((template, _)) => Ty::Adt(template),
                None => ty,
            },
            other => other,
        };
        let Ty::Adt(def) = ty else { return Err(()) };
        let layout = self.res.layout(def).ok_or(())?;
        let variant_row = layout.variants.get(variant as usize).ok_or(())?;
        Ok(variant_row.first)
    }

    /// The type one of a `Result`-like value's payloads has: the generic
    /// `Result`'s argument in that variant's position, or — for a nominal type
    /// that declares its own `Ok`/`Err` variants, which is what an instantiation
    /// of `Result<(), core::fmt::Error>` becomes — that variant's own field.
    ///
    /// A nominal `Result` is `Ty::Adt` at no arguments, so `decompose` answers it
    /// with an empty argument list; a *generic* template reaching here the same
    /// way (no instance row) would be answered with its parameters' own types,
    /// which are not what a payload holds, so that shape is refused instead. The
    /// callers ask for a payload type per variant, and an empty answer there was
    /// the internal error at `lower_result_map`.
    fn result_payload_ty(&mut self, ty: Ty, variant: u32) -> Result<Ty, ()> {
        let Some((template, args)) = self.res.decompose(ty) else { return Err(()) };
        if let Some(payload) = args.get(variant as usize) {
            return Ok(*payload);
        }
        if !self.res.params(template).is_empty() {
            return Err(());
        }
        self.res
            .adt(template)
            .and_then(|adt| adt.variants.get(variant as usize))
            .and_then(|variant| variant.fields.first())
            .map(|field| field.ty)
            .ok_or(())
    }

    /// `operand?`. The operand is a `Result`; its tag decides whether the value is
    /// the `Ok` payload or the `Err` payload, and the `Err` one is returned from
    /// this body — the point of the operator.
    /// `o.unwrap()`: the payload, or the panic rustc ends the program with. The
    /// payload is read only on the path that proved the tag is set.
    fn lower_option_unwrap(&mut self, expr: &TExpr, value: &TExpr, message: Option<&str>) -> Result<Operand, ()> {
        let held = self.lower_expr(value)?;
        let local = self.materialise(held, value.ty);
        let set = self.temp(Ty::Bool);
        self.assign(set, Rvalue::OptionTag { value: Place::of(local), negated: false });
        let dest = self.temp(expr.ty);
        let (some_bb, none_bb, join) = (self.new_block(), self.new_block(), self.new_block());
        self.terminate(Terminator::Switch { cond: Operand::Copy(set), then_bb: some_bb, else_bb: none_bb });

        self.switch_to(some_bb);
        self.assign(dest, Rvalue::OptionPayload(Place::of(local)));
        self.terminate(Terminator::Goto(join));

        self.switch_to(none_bb);
        let index = self.mir.literals.len() as u32;
        // rustc's text for the two is one sentence with the payload's name in it;
        // an `expect` appends the message the program wrote.
        let text = match message {
            Some(message) => format!("called `Option::expect()` on a `None` value: {message}"),
            None => "called `Option::unwrap()` on a `None` value".to_owned(),
        };
        self.mir.literals.push(Literal::text(&text));
        let gone = self.temp(Ty::Unit);
        self.assign(gone, Rvalue::Call { callee: Callee::Panic(index), args: Vec::new() });
        self.panics_at(expr.span);
        self.terminate(Terminator::Unreachable);

        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `o.unwrap_unchecked()`: the payload slot, read with no test of the tag.
    /// rustc's contract makes a `None` here undefined behaviour, so the branch
    /// `unwrap` needs is not written — the read is the whole of the shape.
    fn lower_option_unwrap_unchecked(&mut self, expr: &TExpr, value: &TExpr) -> Result<Operand, ()> {
        let held = self.lower_expr(value)?;
        let local = self.materialise(held, value.ty);
        let dest = self.temp(expr.ty);
        self.assign(dest, Rvalue::OptionPayload(Place::of(local)));
        Ok(Operand::Copy(dest))
    }

    /// `r.unwrap_unchecked()`: the `Ok` variant's payload slot, read with no
    /// discriminant test, for the same reason.
    fn lower_result_unwrap_unchecked(&mut self, expr: &TExpr, value: &TExpr) -> Result<Operand, ()> {
        let Some(prelude) = self.store.prelude else { return Err(()) };
        let held = self.lower_expr(value)?;
        let local = self.materialise(held, value.ty);
        let slot = self.payload_slot(value.ty, prelude.ok)?;
        let dest = self.temp(expr.ty);
        self.assign(dest, Rvalue::Read(Place { local, projections: vec![Projection::Field(slot)] }));
        Ok(Operand::Copy(dest))
    }

    /// `r.ok()`: the `Ok` payload as an `Option`, and `None` for the error. The
    /// payload moves out of one enum and into the other, which is two aggregates
    /// and a branch.
    fn lower_result_ok(&mut self, expr: &TExpr, value: &TExpr) -> Result<Operand, ()> {
        let Some(prelude) = self.store.prelude else { return Err(()) };
        let held = self.lower_expr(value)?;
        let local = self.materialise(held, value.ty);
        let place = Place { local, projections: Vec::new() };
        let slot = self.payload_slot(value.ty, prelude.ok)?;
        let tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(tag, Rvalue::Discriminant(place.clone()));
        let accepted = self.temp(Ty::Bool);
        self.assign(accepted, Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(prelude.ok as i128, Ty::Int(IntTy::I32))));
        let dest = self.temp(expr.ty);
        let (some_bb, none_bb, join) = (self.new_block(), self.new_block(), self.new_block());
        self.terminate(Terminator::Switch { cond: Operand::Copy(accepted), then_bb: some_bb, else_bb: none_bb });

        self.switch_to(some_bb);
        let Ty::Option { elem } = expr.ty else { return Err(()) };
        let payload = self.temp(elem.ty(self.store));
        self.assign(payload, Rvalue::Read(Place { local, projections: vec![Projection::Field(slot)] }));
        self.assign(dest, Rvalue::OptionSome(Operand::Copy(payload)));
        self.terminate(Terminator::Goto(join));

        self.switch_to(none_bb);
        let Ty::Option { elem } = expr.ty else { return Err(()) };
        self.assign(dest, Rvalue::OptionNone { elem });
        self.terminate(Terminator::Goto(join));

        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `s.parse()`: the digits, or the `ParseIntError`. The answer's sign is part
    /// of the value, so success cannot be read off the result word the way the
    /// kernel calls' `-1` is: the backend writes a flag of its own through a
    /// pointer the body passes in, and this branches on that.
    fn lower_parse(
        &mut self,
        declared: Ty,
        payload: Ty,
        error_ty: Ty,
        prelude: Prelude,
        args: Vec<Operand>,
    ) -> Result<Operand, ()> {
        let flag = self.temp(Ty::Bool);
        let borrowed = self.temp(Ty::PrimRef { elem: ElemTy::Bool, mutable: true });
        self.assign(borrowed, Rvalue::Borrow(Place { local: flag, projections: Vec::new() }));
        // Why the digits were refused, written by the routine on the failing path:
        // the kind byte the error carries, which is what its `Display` reads.
        let kind = self.temp(Ty::Int(IntTy::U8));
        let kind_slot = self.temp(Ty::PrimRef { elem: ElemTy::Int(IntTy::U8), mutable: true });
        self.assign(kind_slot, Rvalue::Borrow(Place { local: kind, projections: Vec::new() }));
        let mut args = args;
        args.push(Operand::Copy(borrowed));
        args.push(Operand::Copy(kind_slot));
        // The accumulator is the destination's own width: a 128-bit parse
        // accumulates in a 128-bit word, and the routine is told which by the type
        // it stores.
        let wide = matches!(payload, Ty::Int(int) if int.bits() == 128);
        let raw_ty = match wide {
            true => payload,
            false => Ty::Int(IntTy::I64),
        };
        let raw = self.temp(raw_ty);
        self.assign(raw, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::StrParseInt), args });
        let accepted = self.temp(Ty::Bool);
        self.assign(accepted, Rvalue::Use(Operand::Copy(flag)));

        let dest = self.temp(declared);
        let (ok_bb, err_bb, join) = (self.new_block(), self.new_block(), self.new_block());
        self.terminate(Terminator::Switch { cond: Operand::Copy(accepted), then_bb: ok_bb, else_bb: err_bb });

        self.switch_to(ok_bb);
        let value = self.temp(payload);
        match raw_ty == payload {
            true => self.assign(value, Rvalue::Use(Operand::Copy(raw))),
            false => self.assign(value, Rvalue::Cast { value: Operand::Copy(raw), to: payload }),
        }
        self.assign(dest, Rvalue::Aggregate { variant: Some(prelude.ok), fields: vec![Operand::Copy(value)] });
        self.terminate(Terminator::Goto(join));

        self.switch_to(err_bb);
        let error = self.temp(error_ty);
        self.assign(error, Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(kind)] });
        self.assign(dest, Rvalue::Aggregate { variant: Some(prelude.err), fields: vec![Operand::Copy(error)] });
        self.terminate(Terminator::Goto(join));

        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `o?` where `o` is an `Option`: its payload, or the `None` this body
    /// returns. There is no `FromResidual` here, so the residual's payload is
    /// always nothing and the body's own `Option` payload is irrelevant.
    fn lower_try_option(&mut self, expr: &TExpr, operand: &TExpr) -> Result<Operand, ()> {
        let value = self.lower_expr(operand)?;
        let local = self.materialise(value, operand.ty);
        let held = Place::of(local);
        let set = self.temp(Ty::Bool);
        self.assign(set, Rvalue::OptionTag { value: held.clone(), negated: false });
        let some_bb = self.new_block();
        let none_bb = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(set), then_bb: some_bb, else_bb: none_bb });

        self.switch_to(some_bb);
        let dest = self.temp(expr.ty);
        self.assign(dest, Rvalue::OptionPayload(held));
        self.terminate(Terminator::Goto(join));

        // A `None` ends the body with a `None` of its own: the payload this one
        // would have carried is never written.
        self.switch_to(none_bb);
        let elem = match self.mir.ret {
            Ty::Option { elem } | Ty::OptRef { elem, .. } => elem,
            _ => return Err(()),
        };
        let stopped = self.temp(self.mir.ret);
        self.assign(stopped, Rvalue::OptionNone { elem });
        // A `None` returns from here: the statement's temporaries go, then every
        // scope the body opened — its locals and its parameters — exactly as they
        // would on the path that reaches the end of the function. The drops are
        // flag-guarded, so the join path that does reach its end releases only
        // what this one did not.
        self.exit_temps();
        self.drop_down_to(0);
        self.terminate(Terminator::Return(Some(Operand::Copy(stopped))));

        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `a == b` on two `Option`s: the tags agree, and when they are set so do the
    /// payloads. Four blocks, because an unset tag has no payload to compare and
    /// reading one would be reading a value the option never wrote.
    /// `Option<T> == Option<T>` for an owning payload with its own `PartialEq`:
    /// the same tag walk as [`Self::lower_option_eq`], and the set-tag arm calls
    /// the payload's `eq` on two references into the option slots.
    fn lower_option_payload_eq(
        &mut self,
        expr: &TExpr,
        left: &TExpr,
        right: &TExpr,
        callee: DefId,
        negated: bool,
    ) -> Result<Operand, ()> {
        let Ty::Option { elem } = left.ty else { return Err(()) };
        let borrowed = match elem.ty(self.store) {
            Ty::Adt(def) => Ty::Ref { def, mutable: false },
            Ty::App(app) => Ty::AppRef { app, mutable: false },
            _ => return Err(()),
        };
        let left_value = self.lower_expr(left)?;
        let right_value = self.lower_expr(right)?;
        let left_local = self.materialise(left_value, left.ty);
        let right_local = self.materialise(right_value, right.ty);
        let left_tag = self.temp(Ty::Bool);
        self.assign(left_tag, Rvalue::OptionTag { value: Place::of(left_local), negated: false });
        let right_tag = self.temp(Ty::Bool);
        self.assign(right_tag, Rvalue::OptionTag { value: Place::of(right_local), negated: false });
        let agree = self.temp(Ty::Bool);
        self.assign(agree, Rvalue::Binary(BinOp::Eq, Operand::Copy(left_tag), Operand::Copy(right_tag)));
        let dest = self.temp(Ty::Bool);
        let tags_bb = self.new_block();
        let differ_bb = self.new_block();
        let payload_bb = self.new_block();
        let empty_bb = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(agree), then_bb: tags_bb, else_bb: differ_bb });
        self.switch_to(differ_bb);
        self.assign(dest, Rvalue::Use(Operand::Bool(false)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(tags_bb);
        self.terminate(Terminator::Switch { cond: Operand::Copy(left_tag), then_bb: payload_bb, else_bb: empty_bb });
        self.switch_to(empty_bb);
        self.assign(dest, Rvalue::Use(Operand::Bool(true)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(payload_bb);
        let left_ref = self.temp(borrowed);
        self.assign(left_ref, Rvalue::Borrow(option_payload_place(&Place::of(left_local))));
        let right_ref = self.temp(borrowed);
        self.assign(right_ref, Rvalue::Borrow(option_payload_place(&Place::of(right_local))));
        let equal = self.temp(Ty::Bool);
        self.assign(
            equal,
            Rvalue::Call { callee: Callee::Func(callee), args: vec![Operand::Copy(left_ref), Operand::Copy(right_ref)] },
        );
        self.assign(dest, Rvalue::Use(Operand::Copy(equal)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        if !negated {
            return Ok(Operand::Copy(dest));
        }
        let negated_dest = self.temp(expr.ty);
        self.assign(negated_dest, Rvalue::Unary(UnOp::Not, Operand::Copy(dest)));
        Ok(Operand::Copy(negated_dest))
    }

    fn lower_option_text_payload_eq(
        &mut self,
        expr: &TExpr,
        left: &TExpr,
        right: &TExpr,
        negated: bool,
    ) -> Result<Operand, ()> {
        let left_value = self.lower_expr(left)?;
        let right_value = self.lower_expr(right)?;
        let left_local = self.materialise(left_value, left.ty);
        let right_local = self.materialise(right_value, right.ty);
        let left_tag = self.temp(Ty::Bool);
        self.assign(left_tag, Rvalue::OptionTag { value: Place::of(left_local), negated: false });
        let right_tag = self.temp(Ty::Bool);
        self.assign(right_tag, Rvalue::OptionTag { value: Place::of(right_local), negated: false });
        let agree = self.temp(Ty::Bool);
        self.assign(agree, Rvalue::Binary(BinOp::Eq, Operand::Copy(left_tag), Operand::Copy(right_tag)));
        let dest = self.temp(Ty::Bool);
        let tags_bb = self.new_block();
        let differ_bb = self.new_block();
        let payload_bb = self.new_block();
        let empty_bb = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(agree), then_bb: tags_bb, else_bb: differ_bb });
        self.switch_to(differ_bb);
        self.assign(dest, Rvalue::Use(Operand::Bool(false)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(tags_bb);
        self.terminate(Terminator::Switch { cond: Operand::Copy(left_tag), then_bb: payload_bb, else_bb: empty_bb });
        self.switch_to(empty_bb);
        self.assign(dest, Rvalue::Use(Operand::Bool(true)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(payload_bb);
        let left_view = self.temp(Ty::Str);
        self.assign(left_view, Rvalue::StringView(option_payload_place(&Place::of(left_local))));
        let right_view = self.temp(Ty::Str);
        self.assign(right_view, Rvalue::StringView(option_payload_place(&Place::of(right_local))));
        let equal = self.temp(Ty::Bool);
        self.assign(
            equal,
            Rvalue::Call {
                callee: Callee::Intrinsic(Intrinsic::StrEq),
                args: vec![Operand::Copy(left_view), Operand::Copy(right_view)],
            },
        );
        self.assign(dest, Rvalue::Use(Operand::Copy(equal)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        if !negated {
            return Ok(Operand::Copy(dest));
        }
        let negated_dest = self.temp(expr.ty);
        self.assign(negated_dest, Rvalue::Unary(UnOp::Not, Operand::Copy(dest)));
        Ok(Operand::Copy(negated_dest))
    }

    fn lower_option_tuple_payload_eq(
        &mut self,
        expr: &TExpr,
        left: &TExpr,
        right: &TExpr,
        members: &[DefId],
        negated: bool,
    ) -> Result<Operand, ()> {
        let Ty::Option { elem } = left.ty else { return Err(()) };
        let (fields, boxed) = match elem.ty(self.store) {
            Ty::Tuple(row) => (self.store.tuple_of(row).map(<[Ty]>::to_vec).unwrap_or_default(), false),
            Ty::Box(row) => (vec![self.store.pointee_of(row).ok_or(())?], true),
            _ => return Err(()),
        };
        if fields.len() != members.len() {
            return Err(());
        }
        let left_value = self.lower_expr(left)?;
        let right_value = self.lower_expr(right)?;
        let left_local = self.materialise(left_value, left.ty);
        let right_local = self.materialise(right_value, right.ty);
        let left_tag = self.temp(Ty::Bool);
        self.assign(left_tag, Rvalue::OptionTag { value: Place::of(left_local), negated: false });
        let right_tag = self.temp(Ty::Bool);
        self.assign(right_tag, Rvalue::OptionTag { value: Place::of(right_local), negated: false });
        let agree = self.temp(Ty::Bool);
        self.assign(agree, Rvalue::Binary(BinOp::Eq, Operand::Copy(left_tag), Operand::Copy(right_tag)));
        let dest = self.temp(Ty::Bool);
        let tags_bb = self.new_block();
        let differ_bb = self.new_block();
        let payload_bb = self.new_block();
        let empty_bb = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(agree), then_bb: tags_bb, else_bb: differ_bb });
        self.switch_to(differ_bb);
        self.assign(dest, Rvalue::Use(Operand::Bool(false)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(tags_bb);
        self.terminate(Terminator::Switch { cond: Operand::Copy(left_tag), then_bb: payload_bb, else_bb: empty_bb });
        self.switch_to(empty_bb);
        self.assign(dest, Rvalue::Use(Operand::Bool(true)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(payload_bb);
        let mut payload_left = option_payload_place(&Place::of(left_local));
        let mut payload_right = option_payload_place(&Place::of(right_local));
        if boxed {
            payload_left.projections.push(Projection::Deref);
            payload_right.projections.push(Projection::Deref);
        }
        let fail_bb = self.new_block();
        for (index, (field_ty, callee)) in fields.iter().zip(members.iter()).enumerate() {
            let field_ty = match *field_ty {
                Ty::Box(row) => self.store.pointee_of(row).ok_or(())?,
                other => other,
            };
            let mut left_field = payload_left.clone();
            let mut right_field = payload_right.clone();
            if !boxed {
                left_field.projections.push(Projection::Field(index as u32));
                right_field.projections.push(Projection::Field(index as u32));
            }
            if matches!(fields[index], Ty::Box(_)) {
                left_field.projections.push(Projection::Deref);
                right_field.projections.push(Projection::Deref);
            }
            if let Ty::Vec { elem } = field_ty {
                let usize_ty = Ty::Int(IntTy::Usize);
                let left_len = self.temp(usize_ty);
                self.assign(left_len, Rvalue::Len(left_field.clone()));
                let right_len = self.temp(usize_ty);
                self.assign(right_len, Rvalue::Len(right_field.clone()));
                let same_len = self.temp(Ty::Bool);
                self.assign(same_len, Rvalue::Binary(BinOp::Eq, Operand::Copy(left_len), Operand::Copy(right_len)));
                let at = self.temp(usize_ty);
                self.assign(at, Rvalue::Use(Operand::Int(0, usize_ty)));
                let head = self.new_block();
                let body = self.new_block();
                let step = self.new_block();
                let done = self.new_block();
                self.terminate(Terminator::Switch { cond: Operand::Copy(same_len), then_bb: head, else_bb: fail_bb });
                self.switch_to(head);
                let more = self.temp(Ty::Bool);
                self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(at), Operand::Copy(left_len)));
                self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body, else_bb: done });
                self.switch_to(body);
                let slot_ty = match elem {
                    ElemTy::Adt(def) => Ty::Ref { def, mutable: false },
                    _ => return Err(()),
                };
                let left_slot = self.temp(slot_ty);
                self.assign(left_slot, Rvalue::ElementGet { base: left_field, index: Operand::Copy(at), checked: false });
                let right_slot = self.temp(slot_ty);
                self.assign(right_slot, Rvalue::ElementGet { base: right_field, index: Operand::Copy(at), checked: false });
                let equal = self.temp(Ty::Bool);
                self.assign(
                    equal,
                    Rvalue::Call { callee: Callee::Func(*callee), args: vec![Operand::Copy(left_slot), Operand::Copy(right_slot)] },
                );
                self.terminate(Terminator::Switch { cond: Operand::Copy(equal), then_bb: step, else_bb: fail_bb });
                self.switch_to(step);
                let next_at = self.temp(usize_ty);
                self.assign(next_at, Rvalue::Binary(BinOp::Add, Operand::Copy(at), Operand::Int(1, usize_ty)));
                self.assign(at, Rvalue::Use(Operand::Copy(next_at)));
                self.terminate(Terminator::Goto(head));
                self.switch_to(done);
                continue;
            }
            let borrowed = match field_ty {
                Ty::Adt(def) => Ty::Ref { def, mutable: false },
                Ty::App(app) => Ty::AppRef { app, mutable: false },
                _ => return Err(()),
            };
            let left_ref = self.temp(borrowed);
            self.assign(left_ref, Rvalue::Borrow(left_field));
            let right_ref = self.temp(borrowed);
            self.assign(right_ref, Rvalue::Borrow(right_field));
            let equal = self.temp(Ty::Bool);
            self.assign(
                equal,
                Rvalue::Call { callee: Callee::Func(*callee), args: vec![Operand::Copy(left_ref), Operand::Copy(right_ref)] },
            );
            let next = self.new_block();
            self.terminate(Terminator::Switch { cond: Operand::Copy(equal), then_bb: next, else_bb: fail_bb });
            self.switch_to(next);
        }
        self.assign(dest, Rvalue::Use(Operand::Bool(true)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(fail_bb);
        self.assign(dest, Rvalue::Use(Operand::Bool(false)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        if !negated {
            return Ok(Operand::Copy(dest));
        }
        let negated_dest = self.temp(expr.ty);
        self.assign(negated_dest, Rvalue::Unary(UnOp::Not, Operand::Copy(dest)));
        Ok(Operand::Copy(negated_dest))
    }

    fn lower_option_eq(&mut self, expr: &TExpr, left: &TExpr, right: &TExpr, negated: bool) -> Result<Operand, ()> {
        let Some(prelude) = self.store.prelude else { return Err(()) };
        // A tagged `Option<T>` carries its tag inside the payload slot and a
        // niched `Option<&T>` -- the `OptRef` shape -- beside an address; both
        // answer the tag and the payload through the same two instructions, so
        // the walk below is one.
        let (elem, payload_ty) = match left.ty {
            Ty::Option { elem } => (elem, elem.ty(self.store)),
            Ty::OptRef { elem, mutable, raw } => (elem, Ty::optref_payload(elem, mutable, raw)),
            _ => return Err(()),
        };
        let left_value = self.lower_expr(left)?;
        let right_value = self.lower_expr(right)?;
        let left_local = self.materialise(left_value, left.ty);
        let right_local = self.materialise(right_value, right.ty);
        let left_tag = self.temp(Ty::Bool);
        self.assign(left_tag, Rvalue::OptionTag { value: Place::of(left_local), negated: false });
        let right_tag = self.temp(Ty::Bool);
        self.assign(right_tag, Rvalue::OptionTag { value: Place::of(right_local), negated: false });
        let agree = self.temp(Ty::Bool);
        self.assign(agree, Rvalue::Binary(BinOp::Eq, Operand::Copy(left_tag), Operand::Copy(right_tag)));

        let dest = self.temp(Ty::Bool);
        let tags_bb = self.new_block();
        let differ_bb = self.new_block();
        let payload_bb = self.new_block();
        let empty_bb = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(agree), then_bb: tags_bb, else_bb: differ_bb });

        self.switch_to(differ_bb);
        self.assign(dest, Rvalue::Use(Operand::Bool(false)));
        self.terminate(Terminator::Goto(join));

        // Same tag: `Some` compares its payloads and `None` is equal to itself.
        self.switch_to(tags_bb);
        self.terminate(Terminator::Switch { cond: Operand::Copy(left_tag), then_bb: payload_bb, else_bb: empty_bb });

        self.switch_to(empty_bb);
        self.assign(dest, Rvalue::Use(Operand::Bool(true)));
        self.terminate(Terminator::Goto(join));

        self.switch_to(payload_bb);
        let left_payload = self.temp(payload_ty);
        self.assign(left_payload, Rvalue::OptionPayload(Place::of(left_local)));
        let right_payload = self.temp(payload_ty);
        self.assign(right_payload, Rvalue::OptionPayload(Place::of(right_local)));
        let equal = self.temp(Ty::Bool);
        match elem {
            // A `&str` -- and an `&OsStr`, whose payload is the same pair of
            // words over the same bytes -- compares byte for byte, which is one
            // kernel-free loop in the backend and not an instruction this MIR has.
            ElemTy::Str | ElemTy::Bytes => self.assign(
                equal,
                Rvalue::Call {
                    callee: Callee::Intrinsic(Intrinsic::StrEq),
                    args: vec![Operand::Copy(left_payload), Operand::Copy(right_payload)],
                },
            ),
            ElemTy::Ref { def, .. } if self.store.prelude.is_some_and(|prelude| def == prelude.os_str) => self.assign(
                equal,
                Rvalue::Call {
                    callee: Callee::Intrinsic(Intrinsic::StrEq),
                    args: vec![Operand::Copy(left_payload), Operand::Copy(right_payload)],
                },
            ),
            ElemTy::Adt(def) if self.store.prelude.is_some_and(|prelude| def == prelude.os_str) => self.assign(
                equal,
                Rvalue::Call {
                    callee: Callee::Intrinsic(Intrinsic::StrEq),
                    args: vec![Operand::Copy(left_payload), Operand::Copy(right_payload)],
                },
            ),
            _ => self.assign(equal, Rvalue::Binary(BinOp::Eq, Operand::Copy(left_payload), Operand::Copy(right_payload))),
        }
        self.assign(dest, Rvalue::Use(Operand::Copy(equal)));
        self.terminate(Terminator::Goto(join));

        self.switch_to(join);
        let _ = prelude;
        if !negated {
            return Ok(Operand::Copy(dest));
        }
        let inverted = self.temp(Ty::Bool);
        self.assign(inverted, Rvalue::Unary(UnOp::Not, Operand::Copy(dest)));
        Ok(Operand::Copy(inverted))
    }

    /// `a == b` / `a != b` on two `Result`s: compare the tags, then only the
    /// live variant's payload. Both payloads are `Copy` (the type checker only
    /// admits that shape here), so reading them out of the value is a copy and
    /// a variant that is not live is never read.
    fn lower_result_eq(&mut self, expr: &TExpr, left: &TExpr, right: &TExpr, negated: bool) -> Result<Operand, ()> {
        let prelude = self.store.prelude.ok_or(())?;
        let left_value = self.lower_expr(left)?;
        let right_value = self.lower_expr(right)?;
        let left_local = self.materialise(left_value, left.ty);
        let right_local = self.materialise(right_value, right.ty);
        let left_tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(left_tag, Rvalue::Discriminant(Place::of(left_local)));
        let right_tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(right_tag, Rvalue::Discriminant(Place::of(right_local)));
        let agree = self.temp(Ty::Bool);
        self.assign(agree, Rvalue::Binary(BinOp::Eq, Operand::Copy(left_tag), Operand::Copy(right_tag)));

        let dest = self.temp(Ty::Bool);
        let tags_bb = self.new_block();
        let differ_bb = self.new_block();
        let ok_bb = self.new_block();
        let err_bb = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(agree), then_bb: tags_bb, else_bb: differ_bb });

        self.switch_to(differ_bb);
        self.assign(dest, Rvalue::Use(Operand::Bool(false)));
        self.terminate(Terminator::Goto(join));

        self.switch_to(tags_bb);
        let is_ok = self.temp(Ty::Bool);
        self.assign(
            is_ok,
            Rvalue::Binary(
                BinOp::Eq,
                Operand::Copy(left_tag),
                Operand::Int(prelude.ok as i128, Ty::Int(IntTy::I32)),
            ),
        );
        self.terminate(Terminator::Switch { cond: Operand::Copy(is_ok), then_bb: ok_bb, else_bb: err_bb });

        for (variant, block) in [(prelude.ok, ok_bb), (prelude.err, err_bb)] {
            self.switch_to(block);
            let slot = self.payload_slot(left.ty, variant)?;
            let payload_ty = self.result_payload_ty(left.ty, variant)?;
            if payload_ty == Ty::Unit {
                // Two unit payloads are equal without reading anything.
                self.assign(dest, Rvalue::Use(Operand::Bool(true)));
                self.terminate(Terminator::Goto(join));
                continue;
            }
            let left_payload = self.temp(payload_ty);
            self.assign(left_payload, Rvalue::Read(Place { local: left_local, projections: vec![Projection::Field(slot)] }));
            let right_payload = self.temp(payload_ty);
            self.assign(right_payload, Rvalue::Read(Place { local: right_local, projections: vec![Projection::Field(slot)] }));
            let equal = self.temp(Ty::Bool);
            self.assign(equal, Rvalue::Binary(BinOp::Eq, Operand::Copy(left_payload), Operand::Copy(right_payload)));
            self.assign(dest, Rvalue::Use(Operand::Copy(equal)));
            self.terminate(Terminator::Goto(join));
        }

        self.switch_to(join);
        if !negated {
            return Ok(Operand::Copy(dest));
        }
        let inverted = self.temp(Ty::Bool);
        self.assign(inverted, Rvalue::Unary(UnOp::Not, Operand::Copy(dest)));
        Ok(Operand::Copy(inverted))
    }

    /// `a < b` on two `Option`s: rustc's `PartialOrd for Option<T>`, which is the
    /// tag before the payload — `None` is below every `Some`, two `Some`s are their
    /// payloads' own order, and two `None`s are equal. Five blocks for the same
    /// reason equality has four: an unset tag has no payload to read.
    fn lower_option_ord(&mut self, expr: &TExpr, left: &TExpr, right: &TExpr, op: BinOp) -> Result<Operand, ()> {
        let Ty::Option { elem } = left.ty else { return Err(()) };
        let left_value = self.lower_expr(left)?;
        let right_value = self.lower_expr(right)?;
        let left_local = self.materialise(left_value, left.ty);
        let right_local = self.materialise(right_value, right.ty);
        let left_tag = self.temp(Ty::Bool);
        self.assign(left_tag, Rvalue::OptionTag { value: Place::of(left_local), negated: false });
        let right_tag = self.temp(Ty::Bool);
        self.assign(right_tag, Rvalue::OptionTag { value: Place::of(right_local), negated: false });
        let agree = self.temp(Ty::Bool);
        self.assign(agree, Rvalue::Binary(BinOp::Eq, Operand::Copy(left_tag), Operand::Copy(right_tag)));

        let dest = self.temp(Ty::Bool);
        let tags_bb = self.new_block();
        let differ_bb = self.new_block();
        let payload_bb = self.new_block();
        let empty_bb = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(agree), then_bb: tags_bb, else_bb: differ_bb });

        // Exactly one side is `Some`, and it is the greater one: `a < b` and
        // `a <= b` hold when `a` is the empty side.
        self.switch_to(differ_bb);
        let answer = match op {
            BinOp::Lt | BinOp::Le => Rvalue::Unary(UnOp::Not, Operand::Copy(left_tag)),
            _ => Rvalue::Use(Operand::Copy(left_tag)),
        };
        self.assign(dest, answer);
        self.terminate(Terminator::Goto(join));

        // The same tag: two `None`s are equal and two `Some`s are compared.
        self.switch_to(tags_bb);
        self.terminate(Terminator::Switch { cond: Operand::Copy(left_tag), then_bb: payload_bb, else_bb: empty_bb });

        self.switch_to(empty_bb);
        self.assign(dest, Rvalue::Use(Operand::Bool(matches!(op, BinOp::Le | BinOp::Ge))));
        self.terminate(Terminator::Goto(join));

        self.switch_to(payload_bb);
        let payload_ty = elem.ty(self.store);
        let left_payload = self.temp(payload_ty);
        self.assign(left_payload, Rvalue::OptionPayload(Place::of(left_local)));
        let right_payload = self.temp(payload_ty);
        self.assign(right_payload, Rvalue::OptionPayload(Place::of(right_local)));
        match elem {
            // A text payload orders by its bytes: `StrCmp` answers `-1`, `0` or
            // `1`, and the operator is that integer against zero.
            ElemTy::Str | ElemTy::Bytes => {
                let order = self.temp(Ty::Int(IntTy::I64));
                self.assign(
                    order,
                    Rvalue::Call {
                        callee: Callee::Intrinsic(Intrinsic::StrCmp),
                        args: vec![Operand::Copy(left_payload), Operand::Copy(right_payload)],
                    },
                );
                self.assign(dest, Rvalue::Binary(op, Operand::Copy(order), Operand::Int(0, Ty::Int(IntTy::I64))));
            }
            _ => self.assign(dest, Rvalue::Binary(op, Operand::Copy(left_payload), Operand::Copy(right_payload))),
        }
        self.terminate(Terminator::Goto(join));

        self.switch_to(join);
        let _ = expr;
        Ok(Operand::Copy(dest))
    }

    /// A callable's MIR callee, from its checked type. The same three shapes
    /// `OptionFilter`'s lowering reads.
    fn callable_callee(&self, callee: Operand, ty: Ty) -> Result<Callee, ()> {
        Ok(match (ty, &callee) {
            // The same rule as the value call's: an operand that is a function's
            // own address is the function.
            (_, Operand::FnAddr(def)) => Callee::Func(*def),
            (Ty::FnItem(def), _) => Callee::Func(def),
            (Ty::FnPtr(_), _) => Callee::Ptr(callee),
            (Ty::Closure(_), _) => Callee::Closure(callee),
            _ => return Err(()),
        })
    }

    /// `o.map(f)`: build `f`, branch on the tag, call it on the payload where
    /// it is set and answer `None` where it is not.
    /// `o.and_then(f)`: `f(payload)` where there is a payload. The closure
    /// answers the result `Option` whole, so the `Some` arm is its answer.
    fn lower_option_and_then(&mut self, expr: &TExpr, option: &TExpr, f: &TExpr) -> Result<Operand, ()> {
        let value = self.lower_expr(option)?;
        let held = self.temp(option.ty);
        self.assign(held, Rvalue::Use(value));
        let callee = self.lower_expr(f)?;
        let callee_ty = f.ty;
        // A niche'd `Option<&T>`'s payload is the reference the option holds, so the
        // closure is handed the address rather than the pointee's value.
        let payload_ty = match option.ty {
            Ty::Option { elem } => elem.ty(self.store),
            Ty::OptRef { elem, mutable, raw } => Ty::optref_payload(elem, mutable, raw),
            _ => return Err(()),
        };
        // The answer is an option in either spelling, and the empty arm builds the
        // same one: `{ i1, pointer }` for a reference payload.
        let out_elem = match expr.ty {
            Ty::Option { elem } | Ty::OptRef { elem, .. } => elem,
            _ => return Err(()),
        };
        let some_bb = self.new_block();
        let none_bb = self.new_block();
        let join = self.new_block();
        let dest = self.temp(expr.ty);
        let tag = self.temp(Ty::Bool);
        self.assign(tag, Rvalue::OptionTag { value: Place::of(held), negated: false });
        self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: some_bb, else_bb: none_bb });
        self.switch_to(some_bb);
        let payload = self.temp(payload_ty);
        self.assign(payload, Rvalue::OptionPayload(Place::of(held)));
        let callee_kind = self.callable_callee(callee, callee_ty)?;
        self.assign(dest, Rvalue::Call { callee: callee_kind, args: vec![Operand::Copy(payload)] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(none_bb);
        self.assign(dest, Rvalue::OptionNone { elem: out_elem });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `o.ok_or(e)`: `Ok(payload)` where there is a payload, else `Err(e)`.
    fn lower_option_ok_or(&mut self, expr: &TExpr, option: &TExpr, err: &TExpr) -> Result<Operand, ()> {
        let value = self.lower_expr(option)?;
        let held = self.temp(option.ty);
        self.assign(held, Rvalue::Use(value));
        let err = self.lower_expr(err)?;
        let payload_ty = match option.ty {
            Ty::Option { elem } => elem.ty(self.store),
            Ty::OptRef { elem, mutable, raw } => Ty::optref_payload(elem, mutable, raw),
            _ => return Err(()),
        };
        let prelude = self.store.prelude.ok_or(())?;
        let (ok_bb, err_bb, join) = (self.new_block(), self.new_block(), self.new_block());
        let dest = self.temp(expr.ty);
        let tag = self.temp(Ty::Bool);
        self.assign(tag, Rvalue::OptionTag { value: Place::of(held), negated: false });
        self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: ok_bb, else_bb: err_bb });
        self.switch_to(ok_bb);
        let payload = self.temp(payload_ty);
        self.assign(payload, Rvalue::OptionPayload(Place::of(held)));
        self.assign(dest, Rvalue::Aggregate { variant: Some(prelude.ok), fields: vec![Operand::Copy(payload)] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(err_bb);
        self.assign(dest, Rvalue::Aggregate { variant: Some(prelude.err), fields: vec![err] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `o.ok_or_else(f)`: the same branch as `ok_or`, with the error built by a
    /// closure call on the empty arm instead of a value the call already paid for.
    fn lower_option_ok_or_else(&mut self, expr: &TExpr, option: &TExpr, closure: &TExpr) -> Result<Operand, ()> {
        let value = self.lower_expr(option)?;
        let held = self.temp(option.ty);
        self.assign(held, Rvalue::Use(value));
        // The closure is *made* here and *called* on the empty arm: a capture is
        // part of the call's value either way, and no body of it runs unless the
        // tag is clear.
        let callee = self.lower_expr(closure)?;
        let callee_kind = self.callable_callee(callee, closure.ty)?;
        let (_, payload_ty) = match option.ty {
            Ty::Option { elem } => (elem, elem.ty(self.store)),
            Ty::OptRef { elem, mutable, raw } => (elem, Ty::optref_payload(elem, mutable, raw)),
            _ => return Err(()),
        };
        let prelude = self.store.prelude.ok_or(())?;
        let (_, out_args) = self.res.decompose(expr.ty).ok_or(())?;
        let err_ty = *out_args.get(1).ok_or(())?;
        let (ok_bb, err_bb, join) = (self.new_block(), self.new_block(), self.new_block());
        let dest = self.temp(expr.ty);
        let tag = self.temp(Ty::Bool);
        self.assign(tag, Rvalue::OptionTag { value: Place::of(held), negated: false });
        self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: ok_bb, else_bb: err_bb });
        self.switch_to(ok_bb);
        let payload = self.temp(payload_ty);
        self.assign(payload, Rvalue::OptionPayload(Place::of(held)));
        self.assign(dest, Rvalue::Aggregate { variant: Some(prelude.ok), fields: vec![Operand::Copy(payload)] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(err_bb);
        let err = self.temp(err_ty);
        self.assign(err, Rvalue::Call { callee: callee_kind, args: Vec::new() });
        self.assign(dest, Rvalue::Aggregate { variant: Some(prelude.err), fields: vec![Operand::Copy(err)] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `r.and_then(f)`: `f(value)` where `Ok`, else the `Err` carried whole.
    /// The closure answers a `Result` whole, so the `Ok` arm is its answer.
    fn lower_result_and_then(&mut self, expr: &TExpr, value: &TExpr, f: &TExpr) -> Result<Operand, ()> {
        let operand = self.lower_expr(value)?;
        let local = self.materialise(operand, value.ty);
        let place = Place { local, projections: Vec::new() };
        let prelude = self.store.prelude.ok_or(())?;
        let err_slot = self.payload_slot(value.ty, prelude.err)?;
        let callee = self.lower_expr(f)?;
        let callee_kind = self.callable_callee(callee, f.ty)?;
        let (_, in_args) = self.res.decompose(value.ty).ok_or(())?;
        let tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(tag, Rvalue::Discriminant(place));
        let is_ok = self.temp(Ty::Bool);
        self.assign(is_ok, Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(prelude.ok as i128, Ty::Int(IntTy::I32))));
        let (ok_bb, err_bb, join) = (self.new_block(), self.new_block(), self.new_block());
        let dest = self.temp(expr.ty);
        self.terminate(Terminator::Switch { cond: Operand::Copy(is_ok), then_bb: ok_bb, else_bb: err_bb });
        self.switch_to(ok_bb);
        let ok_slot = self.payload_slot(value.ty, prelude.ok)?;
        let payload = self.temp(in_args[0]);
        self.assign(payload, Rvalue::Read(Place { local, projections: vec![Projection::Field(ok_slot)] }));
        self.assign(dest, Rvalue::Call { callee: callee_kind, args: vec![Operand::Copy(payload)] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(err_bb);
        let carried = self.temp(in_args[1]);
        self.assign(carried, Rvalue::Read(Place { local, projections: vec![Projection::Field(err_slot)] }));
        self.assign(dest, Rvalue::Aggregate { variant: Some(prelude.err), fields: vec![Operand::Copy(carried)] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `r.unwrap_or_else(f)`: the `Ok` payload, or `f(error)`.
    fn lower_result_unwrap_or_else(&mut self, expr: &TExpr, value: &TExpr, f: &TExpr) -> Result<Operand, ()> {
        let operand = self.lower_expr(value)?;
        let local = self.materialise(operand, value.ty);
        let place = Place { local, projections: Vec::new() };
        let prelude = self.store.prelude.ok_or(())?;
        let ok_slot = self.payload_slot(value.ty, prelude.ok)?;
        let err_slot = self.payload_slot(value.ty, prelude.err)?;
        let callee = self.lower_expr(f)?;
        let callee_kind = self.callable_callee(callee, f.ty)?;
        let (_, in_args) = self.res.decompose(value.ty).ok_or(())?;
        let tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(tag, Rvalue::Discriminant(place));
        let is_ok = self.temp(Ty::Bool);
        self.assign(is_ok, Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(prelude.ok as i128, Ty::Int(IntTy::I32))));
        let (ok_bb, err_bb, join) = (self.new_block(), self.new_block(), self.new_block());
        let dest = self.temp(expr.ty);
        self.terminate(Terminator::Switch { cond: Operand::Copy(is_ok), then_bb: ok_bb, else_bb: err_bb });
        self.switch_to(ok_bb);
        let payload = self.temp(in_args[0]);
        self.assign(payload, Rvalue::Read(Place { local, projections: vec![Projection::Field(ok_slot)] }));
        self.assign(dest, Rvalue::Use(Operand::Copy(payload)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(err_bb);
        let carried = self.temp(in_args[1]);
        self.assign(carried, Rvalue::Read(Place { local, projections: vec![Projection::Field(err_slot)] }));
        self.assign(dest, Rvalue::Call { callee: callee_kind, args: vec![Operand::Copy(carried)] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// Release a value this expression threw away. A `String` and a `Vec` own a
    /// buffer the runtime frees by its own statement, and everything else owns
    /// what its glue releases.
    fn drop_value(&mut self, local: Local, ty: Ty) {
        let place = Place { local, projections: Vec::new() };
        match ty {
            Ty::String | Ty::Vec { .. } => {
                let from = self.release_from(&place, None);
                self.emit(Statement::DropVec { base: place, from });
            }
            _ => self.emit(Statement::Drop(place)),
        }
    }

    /// `r.unwrap_or(default)`: the `Ok` payload, or `default` when the `Result`
    /// is `Err`. The default is lowered before the tag is read, so whatever it
    /// calls has run by the time either arm is chosen — rustc evaluates the
    /// argument at the call, not inside the arm that reads it.
    fn lower_result_unwrap_or(&mut self, expr: &TExpr, value: &TExpr, default: &TExpr) -> Result<Operand, ()> {
        let operand = self.lower_expr(value)?;
        let local = self.materialise(operand, value.ty);
        let place = Place { local, projections: Vec::new() };
        let prelude = self.store.prelude.ok_or(())?;
        let ok_slot = self.payload_slot(value.ty, prelude.ok)?;
        let err_slot = self.payload_slot(value.ty, prelude.err)?;
        let fallback = self.lower_expr(default)?;
        let fallback = self.materialise(fallback, default.ty);
        let (_, in_args) = self.res.decompose(value.ty).ok_or(())?;
        let tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(tag, Rvalue::Discriminant(place));
        let is_ok = self.temp(Ty::Bool);
        self.assign(is_ok, Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(prelude.ok as i128, Ty::Int(IntTy::I32))));
        let (ok_bb, err_bb, join) = (self.new_block(), self.new_block(), self.new_block());
        let dest = self.temp(expr.ty);
        self.terminate(Terminator::Switch { cond: Operand::Copy(is_ok), then_bb: ok_bb, else_bb: err_bb });
        self.switch_to(ok_bb);
        let payload = self.temp(in_args[0]);
        self.assign(payload, Rvalue::Read(Place { local, projections: vec![Projection::Field(ok_slot)] }));
        self.assign(dest, Rvalue::Use(Operand::Copy(payload)));
        // The default is this arm's cast-off: rustc evaluates the argument at the
        // call and drops it unused when the payload is the answer. `dest` holds the
        // payload, and the `Result` has nothing left to release — its `Ok` payload
        // moved out and an enum only drops the variant its tag names.
        self.drop_value(fallback, default.ty);
        self.terminate(Terminator::Goto(join));
        self.switch_to(err_bb);
        self.assign(dest, Rvalue::Use(Operand::Copy(fallback)));
        // The `Err` payload is the value this call throws away, and its has to be
        // released: read the payload out of the tag it is behind and drop that
        // place, which is the payload's own glue rather than the enum's.
        let stale = self.temp(in_args[1]);
        self.assign(stale, Rvalue::Read(Place { local, projections: vec![Projection::Field(err_slot)] }));
        self.drop_value(stale, in_args[1]);
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `o.or(optb)`: a whole-option selection, not a payload read. Both operands
    /// are taken by value; the answer is the receiver when its tag is set and
    /// `optb` otherwise. `optb` is built before the tag is read, so its side
    /// effects run on the `Some` path too — the whole difference from `or_else`,
    /// whose body runs only where there is no payload.
    ///
    /// The value that is not the answer is still owned here: on the `Some` path
    /// `held_other` is dead, so it is registered for the statement's own drop and
    /// released once; on the `None` path it is moved into the answer and its flag
    /// is cleared so that drop frees nothing a second time. This build models a
    /// whole option as `{ tag, payload }` for `Ty::Option` and as the niche'd
    /// `{ tag, address }` for `Option<&T>`, and `dest` carries whichever operand
    /// won with a plain `Use`.
    fn lower_option_or(&mut self, expr: &TExpr, this: &TExpr, other: &TExpr) -> Result<Operand, ()> {
        let other_val = self.lower_expr(other)?;
        let held_other = self.temp(other.ty);
        self.assign(held_other, Rvalue::Use(other_val));
        self.defer_temp_drop(held_other);
        let this_val = self.lower_expr(this)?;
        let held_this = self.temp(this.ty);
        self.assign(held_this, Rvalue::Use(this_val));
        let (some_bb, none_bb, join) = (self.new_block(), self.new_block(), self.new_block());
        let dest = self.temp(expr.ty);
        let tag = self.temp(Ty::Bool);
        self.assign(tag, Rvalue::OptionTag { value: Place::of(held_this), negated: false });
        self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: some_bb, else_bb: none_bb });
        self.switch_to(some_bb);
        self.assign(dest, Rvalue::Use(Operand::Copy(held_this)));
        self.set_flag(held_this, false);
        self.terminate(Terminator::Goto(join));
        self.switch_to(none_bb);
        self.assign(dest, Rvalue::Use(Operand::Copy(held_other)));
        self.set_flag(held_other, false);
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `cond.then_some(v)`: `Some(v)` where the condition holds, `None` otherwise.
    ///
    /// rustc evaluates the receiver and then the argument, so the condition is
    /// lowered first and the value second — and the value is lowered *before* the
    /// switch either way, because `then_some` takes it eagerly. The temp holding it
    /// is registered for the statement's own drop: the `None` arm answers without
    /// it, so that arm's drop is what frees a payload nothing owns, and the `Some`
    /// arm clears the flag once the value is in the answer.
    fn lower_bool_then(&mut self, expr: &TExpr, cond: &TExpr, f: &TExpr) -> Result<Operand, ()> {
        let cond_val = self.lower_expr(cond)?;
        let callee = self.lower_expr(f)?;
        let callee_kind = self.callable_callee(callee, f.ty)?;
        let (elem, payload_ty) = match expr.ty {
            Ty::Option { elem } => (elem, elem.ty(self.store)),
            Ty::OptRef { elem, mutable, raw } => (elem, Ty::optref_payload(elem, mutable, raw)),
            _ => return Err(()),
        };
        let (some_bb, none_bb, join) = (self.new_block(), self.new_block(), self.new_block());
        let dest = self.temp(expr.ty);
        self.terminate(Terminator::Switch { cond: cond_val, then_bb: some_bb, else_bb: none_bb });
        self.switch_to(some_bb);
        let value = self.temp(payload_ty);
        self.assign(value, Rvalue::Call { callee: callee_kind, args: Vec::new() });
        self.assign(dest, Rvalue::OptionSome(Operand::Copy(value)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(none_bb);
        self.assign(dest, Rvalue::OptionNone { elem });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    fn lower_bool_then_some(&mut self, expr: &TExpr, cond: &TExpr, value: &TExpr) -> Result<Operand, ()> {
        let cond_val = self.lower_expr(cond)?;
        let value_val = self.lower_expr(value)?;
        let held = self.temp(value.ty);
        self.assign(held, Rvalue::Use(value_val));
        self.defer_temp_drop(held);
        let elem = match expr.ty {
            Ty::Option { elem } => elem,
            Ty::OptRef { elem, .. } => elem,
            _ => return Err(()),
        };
        let (some_bb, none_bb, join) = (self.new_block(), self.new_block(), self.new_block());
        let dest = self.temp(expr.ty);
        self.terminate(Terminator::Switch { cond: cond_val, then_bb: some_bb, else_bb: none_bb });
        self.switch_to(some_bb);
        self.assign(dest, Rvalue::OptionSome(Operand::Copy(held)));
        self.set_flag(held, false);
        self.terminate(Terminator::Goto(join));
        self.switch_to(none_bb);
        self.assign(dest, Rvalue::OptionNone { elem });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    fn lower_option_map(&mut self, expr: &TExpr, option: &TExpr, f: &TExpr) -> Result<Operand, ()> {
        let value = self.lower_expr(option)?;
        let held = self.temp(option.ty);
        self.assign(held, Rvalue::Use(value));
        let callee = self.lower_expr(f)?;
        let callee_ty = f.ty;
        // An `OptRef` input hands the closure the address its payload holds
        // (a reference), and an `OptRef` answer takes the mapped reference
        // back as its payload: both are the `{ i1, ptr }` shape `Option<&T>`
        // already is, so the payload and mapped temps carry the reference
        // types rather than the pointees'.
        let (elem, payload_ty) = match option.ty {
            Ty::Option { elem } => (elem, elem.ty(self.store)),
            Ty::OptRef { elem, mutable, raw } => (elem, Ty::optref_payload(elem, mutable, raw)),
            _ => return Err(()),
        };
        let _ = elem;
        let (out_elem, mapped_ty) = match expr.ty {
            Ty::Option { elem } => (elem, elem.ty(self.store)),
            Ty::OptRef { elem, mutable, raw } => (elem, Ty::optref_payload(elem, mutable, raw)),
            _ => return Err(()),
        };
        let some_bb = self.new_block();
        let none_bb = self.new_block();
        let join = self.new_block();
        let dest = self.temp(expr.ty);
        let tag = self.temp(Ty::Bool);
        self.assign(tag, Rvalue::OptionTag { value: Place::of(held), negated: false });
        self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: some_bb, else_bb: none_bb });
        self.switch_to(some_bb);
        let payload = self.temp(payload_ty);
        self.assign(payload, Rvalue::OptionPayload(Place::of(held)));
        let callee_kind = self.callable_callee(callee, callee_ty)?;
        let mapped = self.temp(mapped_ty);
        self.assign(mapped, Rvalue::Call { callee: callee_kind, args: vec![Operand::Copy(payload)] });
        self.assign(dest, Rvalue::OptionSome(Operand::Copy(mapped)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(none_bb);
        self.assign(dest, Rvalue::OptionNone { elem: out_elem });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `o.copied()` / `o.cloned()`: the option's tag, then the item read out of
    /// the address its payload holds. `text` is a `String`'s clone — the bytes
    /// copied into an allocation of their own — and otherwise the item is the
    /// pointee read by value, which is what a `Copy` payload's `copied` and
    /// `cloned` both are.
    fn lower_option_copied(&mut self, expr: &TExpr, value: &TExpr, text: bool) -> Result<Operand, ()> {
        let held = self.lower_expr(value)?;
        let local = self.materialise(held, value.ty);
        let Ty::OptRef { elem, mutable, raw } = value.ty else { return Err(()) };
        // The answer is an option of the item, and an item that is itself a
        // reference is `Option<&T>` — the niche'd `OptRef` shape, which is the
        // same payload under a different spelling. Both are built here the way
        // `map` builds an option it answers.
        let (out_elem, out_ty) = match expr.ty {
            Ty::Option { elem } => (elem, elem.ty(self.store)),
            Ty::OptRef { elem, mutable, raw } => (elem, Ty::optref_payload(elem, mutable, raw)),
            _ => return Err(()),
        };
        let reference = Ty::optref_payload(elem, mutable, raw);
        let some_bb = self.new_block();
        let none_bb = self.new_block();
        let join = self.new_block();
        let dest = self.temp(expr.ty);
        let tag = self.temp(Ty::Bool);
        self.assign(tag, Rvalue::OptionTag { value: Place::of(local), negated: false });
        self.terminate(Terminator::Switch { cond: Operand::Copy(tag), then_bb: some_bb, else_bb: none_bb });
        self.switch_to(some_bb);
        let pointer = self.temp(reference);
        self.assign(pointer, Rvalue::OptionPayload(Place::of(local)));
        let pointee = Place { local: pointer, projections: vec![Projection::Deref] };
        let item = match text {
            true => {
                let view = self.temp(Ty::Str);
                self.assign(view, Rvalue::MakeStr(pointee));
                let owned = self.temp(Ty::String);
                self.assign(owned, Rvalue::StrToString(Operand::Copy(view)));
                owned
            }
            false => {
                let copied = self.temp(out_ty);
                self.assign(copied, Rvalue::Read(pointee));
                copied
            }
        };
        self.assign(dest, Rvalue::OptionSome(Operand::Copy(item)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(none_bb);
        self.assign(dest, Rvalue::OptionNone { elem: out_elem });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `r.map(f)` / `r.map_err(f)`: branch on the tag, call `f` on the arm it
    /// transforms, and carry the other arm through whole.
    fn lower_result_map(&mut self, expr: &TExpr, value: &TExpr, f: &TExpr, is_err: bool) -> Result<Operand, ()> {
        let operand = self.lower_expr(value)?;
        let local = self.materialise(operand, value.ty);
        let place = Place { local, projections: Vec::new() };
        let prelude = self.store.prelude.ok_or(())?;
        let (ok_slot, err_slot) = (self.payload_slot(value.ty, prelude.ok)?, self.payload_slot(value.ty, prelude.err)?);
        let callee = self.lower_expr(f)?;
        let callee_ty = f.ty;
        let callee_kind = self.callable_callee(callee, callee_ty)?;
        let tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(tag, Rvalue::Discriminant(place.clone()));
        let is_ok = self.temp(Ty::Bool);
        self.assign(is_ok, Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(prelude.ok as i128, Ty::Int(IntTy::I32))));
        let ok_bb = self.new_block();
        let err_bb = self.new_block();
        let join = self.new_block();
        let dest = self.temp(expr.ty);
        self.terminate(Terminator::Switch { cond: Operand::Copy(is_ok), then_bb: ok_bb, else_bb: err_bb });
        // The arm `f` transforms is called; the other is carried whole.
        let transform = |this: &mut Self, bb: Bb, payload_ty: Ty, slot: u32, variant: u32, out_payload_ty: Ty| -> Result<(), ()> {
            this.switch_to(bb);
            let payload = this.temp(payload_ty);
            this.assign(payload, Rvalue::Read(Place { local, projections: vec![Projection::Field(slot)] }));
            let mapped = this.temp(out_payload_ty);
            this.assign(mapped, Rvalue::Call { callee: callee_kind, args: vec![Operand::Copy(payload)] });
            this.assign(dest, Rvalue::Aggregate { variant: Some(variant), fields: vec![Operand::Copy(mapped)] });
            this.terminate(Terminator::Goto(join));
            Ok(())
        };
        // The two payload types are asked of the types themselves, not read out of
        // a `decompose` argument list: an answer of `Result<(), core::fmt::Error>`
        // is the floor's nominal `Result`, which has no arguments to read.
        let (in_variant, in_slot) = if !is_err { (prelude.ok, ok_slot) } else { (prelude.err, err_slot) };
        let (carry_variant, carry_slot) = if !is_err { (prelude.err, err_slot) } else { (prelude.ok, ok_slot) };
        let in_ty = self.result_payload_ty(value.ty, in_variant)?;
        let out_ty = self.result_payload_ty(expr.ty, in_variant)?;
        let carry_ty = self.result_payload_ty(value.ty, carry_variant)?;
        // The carried payload is written into the answer's own variant, so the two
        // types have to be one. They are for every `map`/`map_err` whose answer is
        // an application of the generic `Result`; an answer of the nominal
        // `fmt::Result` carries `()` where the receiver may hold something else,
        // and a value written at the wrong width is not an error a later phase sees.
        if self.result_payload_ty(expr.ty, carry_variant)? != carry_ty {
            return Err(());
        }
        transform(self, if !is_err { ok_bb } else { err_bb }, in_ty, in_slot, in_variant, out_ty)?;
        self.switch_to(if !is_err { err_bb } else { ok_bb });
        let carried = self.temp(carry_ty);
        self.assign(carried, Rvalue::Read(Place { local, projections: vec![Projection::Field(carry_slot)] }));
        self.assign(dest, Rvalue::Aggregate { variant: Some(carry_variant), fields: vec![Operand::Copy(carried)] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `r.inspect_err(f)`: call `f` on the error payload by reference when the
    /// result is `Err`, then hand the same result on. The payload is borrowed
    /// through the field's address, never copied, so an error owning a buffer
    /// stays with the result.
    fn lower_result_inspect(&mut self, expr: &TExpr, value: &TExpr, f: &TExpr) -> Result<Operand, ()> {
        let operand = self.lower_expr(value)?;
        let local = self.materialise(operand, value.ty);
        let place = Place { local, projections: Vec::new() };
        let prelude = self.store.prelude.ok_or(())?;
        let err_slot = self.payload_slot(value.ty, prelude.err)?;
        let payload_ty = self.result_payload_ty(value.ty, prelude.err)?;
        let callee = self.lower_expr(f)?;
        let callee_ty = f.ty;
        let callee_kind = self.callable_callee(callee, callee_ty)?;
        let param_ty = match callee_ty {
            Ty::Closure(id) => self.store.closures.get(id as usize).and_then(|row| row.sig.params.first().copied()),
            Ty::FnPtr(row) => self.store.fn_ptrs.get(row as usize).and_then(|sig| sig.params.first().copied()),
            Ty::FnItem(def) => self.res.sig(def).and_then(|sig| sig.params.first().copied()),
            _ => None,
        }
        .unwrap_or(Ty::Unit);
        let tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(tag, Rvalue::Discriminant(place.clone()));
        let is_ok = self.temp(Ty::Bool);
        self.assign(is_ok, Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(prelude.ok as i128, Ty::Int(IntTy::I32))));
        let ok_bb = self.new_block();
        let err_bb = self.new_block();
        let join = self.new_block();
        let dest = self.temp(expr.ty);
        self.terminate(Terminator::Switch { cond: Operand::Copy(is_ok), then_bb: ok_bb, else_bb: err_bb });
        self.switch_to(ok_bb);
        self.assign(dest, Rvalue::Use(Operand::Copy(local)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(err_bb);
        let slot = Place { local, projections: vec![Projection::Field(err_slot)] };
        let borrowed = self.temp(param_ty);
        self.assign(borrowed, Rvalue::Borrow(slot));
        let called = self.temp(Ty::Unit);
        self.assign(called, Rvalue::Call { callee: callee_kind, args: vec![Operand::Copy(borrowed)] });
        self.assign(dest, Rvalue::Use(Operand::Copy(local)));
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        let _ = payload_ty;
        Ok(Operand::Copy(dest))
    }

    /// `catch_unwind(f)`: build `f`, then call it under the checkpoint. The
    /// checkpoint block runs on the longjmp back and answers `Err(())`; the
    /// value block answers `Ok` with `f`'s return. `CatchUnwind`'s rvalue is
    /// the marker codegen reads to arm the record — the call itself is the
    /// ordinary call in the `value` block.
    fn lower_catch_unwind(&mut self, expr: &TExpr, f: &TExpr, ok: u32, err: u32) -> Result<Operand, ()> {
        let callee = self.lower_expr(f)?;
        let callee_ty = f.ty;
        let callee_kind = self.callable_callee(callee, callee_ty)?;
        let prelude = self.store.prelude.ok_or(())?;
        let (_, args) = self.res.decompose(expr.ty).ok_or(())?;
        let payload_ty = args[0];
        let value_slot = self.temp(payload_ty);
        let caught_bb = self.new_block();
        let call_bb = self.new_block();
        let join = self.new_block();
        let dest = self.temp(expr.ty);
        self.terminate(Terminator::Goto(call_bb));
        // The landing block: the unwind record's cleanup lands here through
        // codegen's checkpoint form. It answers `Err(())`.
        self.switch_to(caught_bb);
        self.assign(dest, Rvalue::Aggregate { variant: Some(err), fields: vec![Operand::Unit] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(call_bb);
        // The checkpoint arm comes first: codegen wraps everything after it
        // in this block — the call and the `Ok` answer — with a `setjmp`
        // whose longjmp lands in the caught block above. `Rvalue::CatchUnwind`
        // carries the callee and the value local for that wrapping.
        let called = self.temp(payload_ty);
        let marker = self.temp(expr.ty);
        self.assign(marker, Rvalue::CatchUnwind { callee, value: called });
        self.assign(called, Rvalue::Call { callee: callee_kind, args: Vec::new() });
        self.assign(value_slot, Rvalue::Use(Operand::Copy(called)));
        let _ = (ok, prelude);
        self.assign(dest, Rvalue::Aggregate { variant: Some(ok), fields: vec![Operand::Copy(value_slot)] });
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    fn lower_try(&mut self, expr: &TExpr, operand: &TExpr, ok: u32, err: u32, convert: Option<DefId>) -> Result<Operand, ()> {
        let value = self.lower_expr(operand)?;
        let local = self.materialise(value, operand.ty);
        let place = Place { local, projections: Vec::new() };
        let ok_slot = self.payload_slot(operand.ty, ok)?;
        let err_slot = self.payload_slot(operand.ty, err)?;
        let Some((ret_template, ret_args)) = self.res.decompose(self.mir.ret) else { return Err(()) };
        let _ = ret_template;
        // The body's `Err` type: the generic `Result`'s second argument, or — for a
        // nominal `Result` like `core::fmt::Result` — the `Err` variant's own field.
        let returned_err = match ret_args.get(1) {
            Some(error) => *error,
            None => {
                let Ty::Adt(def) = self.mir.ret else { return Err(()) };
                let field = self
                    .res
                    .adt(def)
                    .and_then(|adt| adt.variants.get(err as usize))
                    .and_then(|variant| variant.fields.first())
                    .map(|field| field.ty);
                field.ok_or(())?
            }
        };

        let tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(tag, Rvalue::Discriminant(place.clone()));
        let accepted = self.temp(Ty::Bool);
        self.assign(accepted, Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(ok as i128, Ty::Int(IntTy::I32))));
        let ok_bb = self.new_block();
        let err_bb = self.new_block();
        let join = self.new_block();
        self.terminate(Terminator::Switch { cond: Operand::Copy(accepted), then_bb: ok_bb, else_bb: err_bb });

        self.switch_to(ok_bb);
        let dest = self.temp(expr.ty);
        if expr.ty == Ty::Unit {
            self.assign(dest, Rvalue::Use(Operand::Unit));
        } else {
            let payload = Place { local, projections: vec![Projection::Field(ok_slot)] };
            self.assign(dest, Rvalue::Read(payload));
        }
        self.terminate(Terminator::Goto(join));

        self.switch_to(err_bb);
        // The payload is read at the operand's own error type: when the body's is a
        // different one, the conversion is what turns it, and a read typed at the
        // body's would hand the conversion a value the operand never wrote.
        let read_ty = if convert.is_some() { self.operand_error_ty(operand.ty, err)? } else { returned_err };
        let operand_error = self.temp(read_ty);
        self.assign(operand_error, Rvalue::Read(Place { local, projections: vec![Projection::Field(err_slot)] }));
        // `Err(From::from(e))`: the floor's conversion, called with the operand's
        // own error. The argument is moved into the callee, which is the value the
        // box it returns then owns.
        let error = match convert {
            Some(callee) => {
                let converted = self.temp(returned_err);
                self.assign(converted, Rvalue::Call { callee: Callee::Func(callee), args: vec![Operand::Copy(operand_error)] });
                converted
            }
            None => operand_error,
        };
        let ret_ty = self.mir.ret;
        let stopped = self.temp(ret_ty);
        self.assign(stopped, Rvalue::Aggregate { variant: Some(err), fields: vec![Operand::Copy(error)] });
        // The `?` returns from here: the statement's temporaries go, then every
        // scope the body opened — locals and parameters in one reverse-declaration
        // walk — as they would on the path that falls off the end.
        self.exit_temps();
        self.drop_down_to(0);
        self.terminate(Terminator::Return(Some(Operand::Copy(stopped))));

        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// `for entry in read_dir(…)`. There is no `Iterator` trait here, so the loop
    /// is lowered to the one step it needs: a `readdir` per turn, and a tag that
    /// says whether the directory is finished. A failing read binds its `Err` for
    /// the body one last time and then ends the loop, so a directory that fails
    /// halfway cannot spin.
    fn lower_for_read_dir(
        &mut self,
        var: busty_typeck::LocalId,
        iter: &TExpr,
        result: Ty,
        ok: u32,
        err: u32,
        label: Option<String>, body: &TBlock,
    ) -> Result<Operand, ()> {
        let Some(prelude) = self.store.prelude else { return Err(()) };
        let walked = self.lower_expr(iter)?;
        let dir = self.materialise(walked, iter.ty);
        // A directory the loop's own head built is the loop's to release: nothing
        // else owns that slot, and a `ReadDir` no one drops is one `DIR *` per
        // walk. Registering it as a temporary of the statement the loop is in is
        // the drop, exactly once and on every way out — the exhausted walk, a
        // `break` to this block's exit, a `?` or `return` in the body, and a walk
        // the body leaves half-read.
        //
        // `for e in entries` moves the binding (reading a local clears its flag),
        // so the loop owns it too. A directory the head only *copies* out of
        // storage — a field, a dereference — is still its owner's to release, and
        // registering that copy here would close one descriptor twice.
        let copied_from_storage = matches!(
            iter.kind,
            TExprKind::Read { .. } | TExprKind::ReadField { .. } | TExprKind::DerefRead { .. }
        );
        if !copied_from_storage {
            self.defer_temp_drop(dir);
        }
        // The entry a `readdir` writes into: a fixed 256-byte buffer with no heap
        // behind it, which the kernel call fills with a NUL-terminated name.
        let entry = self.temp(Ty::Adt(prelude.dir_entry));
        let head = self.new_block();
        let some_bb = self.new_block();
        let empty_bb = self.new_block();
        let failed_bb = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let status = self.temp(Ty::Int(IntTy::I32));
        let args = vec![
            self.borrow_local(dir, prelude.read_dir, true),
            self.borrow_local(entry, prelude.dir_entry, true),
        ];
        self.assign(status, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::ReadDirNext), args });
        let filled = self.temp(Ty::Bool);
        self.assign(filled, Rvalue::Binary(BinOp::Gt, Operand::Copy(status), Operand::Int(0, Ty::Int(IntTy::I32))));
        self.terminate(Terminator::Switch { cond: Operand::Copy(filled), then_bb: some_bb, else_bb: empty_bb });

        self.switch_to(empty_bb);
        let finished = self.temp(Ty::Bool);
        self.assign(finished, Rvalue::Binary(BinOp::Eq, Operand::Copy(status), Operand::Int(0, Ty::Int(IntTy::I32))));
        self.terminate(Terminator::Switch { cond: Operand::Copy(finished), then_bb: exit, else_bb: failed_bb });

        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head, exit, depth: self.scopes.len() });

        // One entry: `Ok(entry)`, then the body, then the next turn.
        self.switch_to(some_bb);
        self.assign(
            Local(var),
            Rvalue::Aggregate { variant: Some(ok), fields: vec![Operand::Copy(entry)] },
        );
        self.lower_block(body, None)?;
        if self.open {
            // A loop body runs more than once: its tail expression's temporaries
            // are this turn's.
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(head));
        }

        // A read that failed: `Err(Error { code })` for the body's last turn. A
        // `continue` from that turn leaves the loop rather than going back to the
        // head, where the same failure would be read again and again.
        self.loops.pop();
        self.loops.push(LoopTarget { label, head: exit, exit, depth: self.scopes.len() });

        self.switch_to(failed_bb);
        let kind = self.temp(Ty::Int(IntTy::U8));
        self.assign(kind, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::OsErrorKind), args: Vec::new() });
        let raw = self.temp(Ty::Int(IntTy::I32));
        self.assign(raw, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::Errno), args: Vec::new() });
        let error = self.temp(Ty::Adt(prelude.error));
        self.assign(
            error,
            Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(kind), Operand::Copy(raw)] },
        );
        self.assign(
            Local(var),
            Rvalue::Aggregate { variant: Some(err), fields: vec![Operand::Copy(error)] },
        );
        self.lower_block(body, None)?;
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(exit));
        }

        self.loops.pop();
        self.switch_to(exit);
        let _ = result;
        Ok(Operand::Unit)
    }

    /// A prelude routine's call. The backend's part is the kernel operation; what
    /// the program wrote is a `Result`, and a fallible operation's raw `-1` is
    /// turned into the error variant here.
    fn lower_intrinsic(&mut self, intrinsic: Intrinsic, declared: Ty, args: Vec<Operand>) -> Result<Operand, ()> {
        let Some(prelude) = self.store.prelude else { return Err(()) };
        if intrinsic == Intrinsic::StrFromUtf8Unchecked {
            // The same pair of words the checked sibling validates, handed back
            // as `&str` with no validation call at all.
            let place = match args.first() {
                Some(Operand::Copy(local)) => Place { local: *local, projections: Vec::new() },
                Some(other) => {
                    let local = self.materialise(other.clone(), Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false, raw: false });
                    Place { local, projections: Vec::new() }
                }
                None => return Err(()),
            };
            let value = self.temp(Ty::Str);
            self.assign(value, Rvalue::MakeStr(place));
            return Ok(Operand::Copy(value));
        }
        match self.res.decompose(declared) {
            Some((template, result_args)) if template == prelude.result && result_args.len() == 2 => {
                let (payload, error) = (result_args[0], result_args[1]);
                self.lower_fallible(intrinsic, declared, payload, error, prelude, args)
            }
            _ => {
                let temp = self.temp(declared);
                self.assign(temp, Rvalue::Call { callee: Callee::Intrinsic(intrinsic), args });
                Ok(Operand::Copy(temp))
            }
        }
    }

    /// A `SeekFrom` as the two values `lseek` takes: the offset, and the whence it
    /// is counted from. `Start` is `SEEK_SET`, `Current` is `SEEK_CUR` and `End` is
    /// `SEEK_END`, which is not the order the enum declares them in.
    fn lower_seek_from(&mut self, operand: Operand) -> Result<(Operand, Operand), ()> {
        let Some(prelude) = self.store.prelude else { return Err(()) };
        let local = self.materialise(operand, Ty::Adt(prelude.seek_from));
        let place = Place { local, projections: Vec::new() };
        let offset = self.temp(Ty::Int(IntTy::I64));
        let whence = self.temp(Ty::Int(IntTy::I32));
        let tag = self.temp(Ty::Int(IntTy::I32));
        self.assign(tag, Rvalue::Discriminant(place.clone()));
        let start_bb = self.new_block();
        let other_bb = self.new_block();
        let current_bb = self.new_block();
        let end_bb = self.new_block();
        let join = self.new_block();
        let reading = self.temp(Ty::Bool);
        self.assign(reading, Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(0, Ty::Int(IntTy::I32))));
        self.terminate(Terminator::Switch { cond: Operand::Copy(reading), then_bb: start_bb, else_bb: other_bb });
        self.switch_to(start_bb);
        self.seek_arm(place.clone(), prelude.seek_from, 0, &offset, &whence, 0);
        self.terminate(Terminator::Goto(join));
        self.switch_to(other_bb);
        let ending = self.temp(Ty::Bool);
        self.assign(ending, Rvalue::Binary(BinOp::Eq, Operand::Copy(tag), Operand::Int(1, Ty::Int(IntTy::I32))));
        self.terminate(Terminator::Switch { cond: Operand::Copy(ending), then_bb: end_bb, else_bb: current_bb });
        self.switch_to(end_bb);
        self.seek_arm(place.clone(), prelude.seek_from, 1, &offset, &whence, 2);
        self.terminate(Terminator::Goto(join));
        self.switch_to(current_bb);
        self.seek_arm(place, prelude.seek_from, 2, &offset, &whence, 1);
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
        Ok((Operand::Copy(offset), Operand::Copy(whence)))
    }

    /// One `SeekFrom` arm: the payload it carries, and the `whence` it means.
    fn seek_arm(&mut self, place: Place, def: DefId, variant: u32, offset: &Local, whence: &Local, whence_value: i32) {
        let slot = self.payload_slot(Ty::Adt(def), variant).unwrap_or(variant + 1);
        let payload = Place { local: place.local, projections: vec![Projection::Field(slot)] };
        self.assign(*offset, Rvalue::Read(payload));
        self.assign(*whence, Rvalue::Use(Operand::Int(whence_value as i128, Ty::Int(IntTy::I32))));
    }

    /// A fallible prelude routine: the raw call, then the `Result` the source
    /// declared. The error kind is read from `errno` in the failing block itself,
    /// before any other call can overwrite it.
    fn lower_fallible(
        &mut self,
        intrinsic: Intrinsic,
        declared: Ty,
        payload: Ty,
        error_ty: Ty,
        prelude: Prelude,
        args: Vec<Operand>,
    ) -> Result<Operand, ()> {
        let mut args = args;
        // Where an operation fills a value in place, the place exists before the
        // call and the payload is that value once the call has succeeded.
        let mut filled: Option<Local> = None;
        match intrinsic {
            Intrinsic::FsMetadata => {
                let metadata = self.temp(payload);
                self.assign(
                    metadata,
                    Rvalue::Aggregate {
                        variant: None,
                        fields: vec![Operand::Int(0, Ty::Int(IntTy::U64)), Operand::Int(0, Ty::Int(IntTy::U32))],
                    },
                );
                args.push(self.borrow_local(metadata, prelude.metadata, true));
                filled = Some(metadata);
            }
            // `output()` fills the `Output` in place: its three fields are written
            // by the backend, not gathered from one returned word.
            Intrinsic::CommandOutput => {
                let output = self.temp(payload);
                args.push(self.borrow_local(output, prelude.output, true));
                filled = Some(output);
            }
            // `status()` fills its `ExitStatus` in place for the same reason: the
            // backend writes the wait status word, not a value it returns.
            Intrinsic::CommandStatus => {
                let status = self.temp(payload);
                args.push(self.borrow_local(status, prelude.exit_status, true));
                filled = Some(status);
            }
            Intrinsic::FileSeek => {
                let Some(from) = args.pop() else { return Err(()) };
                let (offset, whence) = self.lower_seek_from(from)?;
                args.push(offset);
                args.push(whence);
            }
            // The path is written where it is read: one `getcwd` fills the
            // `PathBuf` this arm hands the backend, and the call's word is only
            // whether it succeeded.
            Intrinsic::CurrentDir => {
                let path = self.temp(payload);
                args.push(self.borrow_local(path, prelude.path_buf, true));
                filled = Some(path);
            }
            _ => {}
        }
        // The bytes a UTF-8 check reads are the argument's own place, kept before
        // the call consumes the operand list.
        let checked_bytes = match intrinsic {
            Intrinsic::StrFromUtf8 => match args.first() {
                Some(Operand::Copy(local)) => Some(Place { local: *local, projections: Vec::new() }),
                _ => return Err(()),
            },
            _ => None,
        };
        let raw_ty = Ty::Int(IntTy::I64);
        let raw = self.temp(raw_ty);
        self.assign(raw, Rvalue::Call { callee: Callee::Intrinsic(intrinsic), args });

        let ok_bb = self.new_block();
        let err_bb = self.new_block();
        let join = self.new_block();
        let accepted = self.temp(Ty::Bool);
        let test = match intrinsic {
            Intrinsic::StrFromUtf8 => Rvalue::Binary(BinOp::Eq, Operand::Copy(raw), Operand::Int(0, raw_ty)),
            _ => Rvalue::Binary(BinOp::Ge, Operand::Copy(raw), Operand::Int(0, raw_ty)),
        };
        self.assign(accepted, test);
        self.terminate(Terminator::Switch { cond: Operand::Copy(accepted), then_bb: ok_bb, else_bb: err_bb });

        let dest = self.temp(declared);

        self.switch_to(ok_bb);
        let payload_value = match intrinsic {
            Intrinsic::FsCreateDirAll | Intrinsic::FsRemoveFile | Intrinsic::FsWrite => Operand::Unit,
            Intrinsic::FsReadDir => {
                let value = self.temp(payload);
                self.assign(value, Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(raw)] });
                Operand::Copy(value)
            }
            Intrinsic::FileOpen | Intrinsic::FileCreate => {
                let value = self.temp(payload);
                self.assign(value, Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(raw)] });
                Operand::Copy(value)
            }
            Intrinsic::FsMetadata => Operand::Copy(filled.ok_or(())?),
            Intrinsic::StrFromUtf8 => {
                let value = self.temp(Ty::Str);
                self.assign(value, Rvalue::MakeStr(checked_bytes.ok_or(())?));
                Operand::Copy(value)
            }
            // The count `sysconf` answered is the `NonZeroUsize` the source
            // declares: a plain struct over its integer, built here the way the
            // backend's own aggregate would be, and only on the arm where the
            // count is positive.
            Intrinsic::AvailableParallelism => {
                let count = self.temp(Ty::Int(IntTy::Usize));
                self.assign(count, Rvalue::Cast { value: Operand::Copy(raw), to: Ty::Int(IntTy::Usize) });
                let value = self.temp(payload);
                self.assign(value, Rvalue::Aggregate { variant: None, fields: vec![Operand::Copy(count)] });
                Operand::Copy(value)
            }
            // The digits are read at a `u64`'s width and narrowed here: the
            // payload is the `u32`, `u8` or `i16` the source's expectation named.
            Intrinsic::StrParseInt => {
                let value = self.temp(payload);
                self.assign(value, Rvalue::Cast { value: Operand::Copy(raw), to: payload });
                Operand::Copy(value)
            }
            Intrinsic::CommandOutput | Intrinsic::CommandStatus => Operand::Copy(filled.ok_or(())?),
            Intrinsic::CurrentDir => Operand::Copy(filled.ok_or(())?),
            _ => Operand::Copy(raw),
        };
        let fields = match matches!(intrinsic, Intrinsic::FsCreateDirAll | Intrinsic::FsRemoveFile | Intrinsic::FsWrite) {
            true => Vec::new(),
            false => vec![payload_value],
        };
        self.assign(dest, Rvalue::Aggregate { variant: Some(prelude.ok), fields });
        self.terminate(Terminator::Goto(join));

        self.switch_to(err_bb);
        // The error value is the kind's own type: an `io::Error` for a kernel call,
        // and the `Utf8Error` a byte string that is not text produces.
        let (error_ty, fields) = match intrinsic {
            Intrinsic::StrFromUtf8 => {
                // The check packs both numbers an `Utf8Error` carries into its one
                // answer, `((valid_up_to + 1) << 3) | error_len`, and the error
                // keeps that word: `valid_up_to` unpacks it in the backend and
                // `error_len` in source, so both read the slot the check wrote.
                let packed = self.temp(Ty::Int(IntTy::Usize));
                self.assign(packed, Rvalue::Cast { value: Operand::Copy(raw), to: Ty::Int(IntTy::Usize) });
                (error_ty, vec![Operand::Copy(packed)])
            }
            // A `parse` failure carries no `errno`: the kind byte says only that
            // the digits were not a number of this width, and `raw_os_error` is
            // `None` — the `0` this build stores instead of an errno. No payload
            // either: the kind is the whole of what it says.
            Intrinsic::StrParseInt => {
                let no_text = self.empty_error_text();
                (
                    error_ty,
                    vec![Operand::Int(1, Ty::Int(IntTy::U8)), Operand::Int(0, Ty::Int(IntTy::I32)), Operand::Copy(no_text)],
                )
            }
            _ => {
                let kind = self.temp(Ty::Int(IntTy::U8));
                self.assign(
                    kind,
                    Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::OsErrorKind), args: Vec::new() },
                );
                let raw = self.temp(Ty::Int(IntTy::I32));
                self.assign(raw, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::Errno), args: Vec::new() });
                // The kernel names its own failure through `errno`, so the text
                // `Display` prints is `strerror`'s and the payload is empty.
                let no_text = self.empty_error_text();
                (
                    Ty::Adt(prelude.error),
                    vec![Operand::Copy(kind), Operand::Copy(raw), Operand::Copy(no_text)],
                )
            }
        };
        let error = self.temp(error_ty);
        self.assign(error, Rvalue::Aggregate { variant: None, fields });
        self.assign(dest, Rvalue::Aggregate { variant: Some(prelude.err), fields: vec![Operand::Copy(error)] });
        self.terminate(Terminator::Goto(join));

        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// The empty `String` an `io::Error` carries when no payload gave it text —
    /// a kernel failure, where `Display` prints `strerror` instead.
    fn empty_error_text(&mut self) -> Local {
        let text = self.temp(Ty::String);
        self.assign(text, Rvalue::StringNew);
        text
    }

    /// `for x in slice`. The index is the loop's counter and each element is read
    /// into the binding; the read carries the same bounds check an `s[i]` would,
    /// so a loop cannot walk off the end even if the length changed underneath it.
    fn lower_for_slice(&mut self, var: busty_typeck::LocalId, slice: &TExpr, by_ref: bool, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        let value = self.lower_expr(slice)?;
        let slice_local = self.temp(slice.ty);
        self.assign(slice_local, Rvalue::Use(value));
        let slice_place = Place { local: slice_local, projections: Vec::new() };
        let index = self.temp(Ty::Int(IntTy::Usize));
        self.assign(index, Rvalue::Use(Operand::Int(0, Ty::Int(IntTy::Usize))));
        let len = self.temp(Ty::Int(IntTy::Usize));
        self.assign(len, Rvalue::Len(slice_place.clone()));
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let cond = self.temp(Ty::Bool);
        self.assign(cond, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(cond), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let element = self.temp(self.mir.locals.get(var as usize).copied().unwrap_or(Ty::Unit));
        let value = match by_ref {
            // The element's address, checked exactly as an index read is.
            true => Rvalue::ElementRef { base: slice_place, index: Operand::Copy(index) },
            false => Rvalue::Index { base: slice_place, index: Operand::Copy(index) },
        };
        self.assign(element, value);
        self.assign(Local(var), Rvalue::Use(Operand::Copy(element)));
        // A loop body runs more than once: the temporaries its tail expression
        // built are this turn's, and go before the next turn begins.
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, Ty::Int(IntTy::Usize))));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        Ok(Operand::Unit)
    }

    /// `for c in s.chars()`: one decode per turn. `at` walks the bytes, the
    /// decode hands back the scalar value at it and the offset just past it, and
    /// the loop ends when `at` reaches the length. A `&str` is always valid UTF-8
    /// here — a literal is, and a `String` is only ever built from one — so the
    /// decode has no failure to report and no `Result` to hand back.
    fn lower_for_chars(&mut self, var: busty_typeck::LocalId, string: &TExpr, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        let value = self.lower_expr(string)?;
        let string_local = self.temp(string.ty);
        self.assign(string_local, Rvalue::Use(value));
        let string_place = Place { local: string_local, projections: Vec::new() };
        let at = self.temp(Ty::Int(IntTy::Usize));
        self.assign(at, Rvalue::Use(Operand::Int(0, Ty::Int(IntTy::Usize))));
        let len = self.temp(Ty::Int(IntTy::Usize));
        self.assign(len, Rvalue::Len(string_place.clone()));
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let cond = self.temp(Ty::Bool);
        self.assign(cond, Rvalue::Binary(BinOp::Lt, Operand::Copy(at), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(cond), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let scalar = self.temp(Ty::Char);
        self.assign(
            scalar,
            Rvalue::StrCharStep { base: string_place, at: Operand::Copy(at), next: at },
        );
        self.assign(Local(var), Rvalue::Use(Operand::Copy(scalar)));
        // A loop body runs more than once: the temporaries its tail expression
        // built are this turn's, and go before the next turn begins.
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        Ok(Operand::Unit)
    }

    /// `for (i, c) in s.char_indices()`: the same walk as [`Self::lower_for_chars`],
    /// with the byte offset the scalar started at read before the decode advances
    /// it. The index is the position the step *began* at, which is rustc's: `é` is
    /// one scalar at 0 and 2 bytes long, so the next turn's index is 2.
    fn lower_for_char_indices(
        &mut self,
        index_var: busty_typeck::LocalId,
        char_var: busty_typeck::LocalId,
        string: &TExpr,
        label: Option<String>, body: &TBlock,
    ) -> Result<Operand, ()> {
        let value = self.lower_expr(string)?;
        let string_local = self.temp(string.ty);
        self.assign(string_local, Rvalue::Use(value));
        let string_place = Place { local: string_local, projections: Vec::new() };
        let at = self.temp(Ty::Int(IntTy::Usize));
        self.assign(at, Rvalue::Use(Operand::Int(0, Ty::Int(IntTy::Usize))));
        let len = self.temp(Ty::Int(IntTy::Usize));
        self.assign(len, Rvalue::Len(string_place.clone()));
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let cond = self.temp(Ty::Bool);
        self.assign(cond, Rvalue::Binary(BinOp::Lt, Operand::Copy(at), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(cond), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let start = self.temp(Ty::Int(IntTy::Usize));
        self.assign(start, Rvalue::Use(Operand::Copy(at)));
        let scalar = self.temp(Ty::Char);
        self.assign(
            scalar,
            Rvalue::StrCharStep { base: string_place, at: Operand::Copy(at), next: at },
        );
        self.assign(Local(index_var), Rvalue::Use(Operand::Copy(start)));
        self.assign(Local(char_var), Rvalue::Use(Operand::Copy(scalar)));
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        Ok(Operand::Unit)
    }

    /// `a.chain(b)` over two vectors: `a`'s elements, then `b`'s, in one buffer.
    fn lower_vec_chain(&mut self, expr: &TExpr, first: &TExpr, second: &TExpr) -> Result<Operand, ()> {
        let Ty::Vec { elem } = expr.ty else { return Err(()) };
        let one = self.lower_expr(first)?;
        let left = self.temp(first.ty);
        self.assign(left, Rvalue::Use(one));
        let two = self.lower_expr(second)?;
        let right = self.temp(second.ty);
        self.assign(right, Rvalue::Use(two));
        let left_place = Place { local: left, projections: Vec::new() };
        let right_place = Place { local: right, projections: Vec::new() };
        let usize_ty = Ty::Int(IntTy::Usize);
        let cap = self.temp(usize_ty);
        let left_len = self.temp(usize_ty);
        self.assign(left_len, Rvalue::Len(left_place.clone()));
        let right_len = self.temp(usize_ty);
        self.assign(right_len, Rvalue::Len(right_place.clone()));
        self.assign(cap, Rvalue::Binary(BinOp::Add, Operand::Copy(left_len), Operand::Copy(right_len)));
        let dest = self.temp(expr.ty);
        self.assign(dest, Rvalue::VecWithCapacity { elem, cap: Operand::Copy(cap) });
        let dest_place = Place { local: dest, projections: Vec::new() };
        // Both halves are released without element glue: every element moves into
        // the result, so neither half has one left for its own drop to release.
        for release in [VecRelease { local: left, from: None }, VecRelease { local: right, from: None }] {
            self.temp_releases.push(release.clone());
            self.drops.push(release);
        }
        for (source, len) in [(left_place.clone(), left_len), (right_place.clone(), right_len)] {
            let index = self.temp(usize_ty);
            self.assign(index, Rvalue::Use(Operand::Int(0, usize_ty)));
            let head = self.new_block();
            let body = self.new_block();
            let step = self.new_block();
            let exit = self.new_block();
            self.terminate(Terminator::Goto(head));
            self.switch_to(head);
            let cond = self.temp(Ty::Bool);
            self.assign(cond, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(len)));
            self.terminate(Terminator::Switch { cond: Operand::Copy(cond), then_bb: body, else_bb: exit });
            self.switch_to(body);
            let element = self.temp(elem.ty(self.store));
            self.assign(element, Rvalue::Index { base: source, index: Operand::Copy(index) });
            self.emit(Statement::Push { base: dest_place.clone(), value: Operand::Copy(element) });
            self.terminate(Terminator::Goto(step));
            self.switch_to(step);
            self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, usize_ty)));
            self.terminate(Terminator::Goto(head));
            self.switch_to(exit);
        }
        self.drops.pop();
        self.drops.pop();
        self.emit(Statement::ReleaseVec { base: left_place });
        self.emit(Statement::ReleaseVec { base: right_place });
        Ok(Operand::Copy(dest))
    }

    /// `for part in text.split(c)`: one `Split::next` per turn, borrowed as the
    /// `&mut Split` that call takes, and the turn is over when it answers `None`.
    fn lower_for_split(&mut self, var: busty_typeck::LocalId, split: &TExpr, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        let value = self.lower_expr(split)?;
        let iter_local = self.temp(split.ty);
        self.assign(iter_local, Rvalue::Use(value));
        let part_ty = Ty::Option { elem: busty_store::ElemTy::Str };
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let Ty::Adt(split_def) = split.ty else { return Err(()) };
        let borrowed_ty = Ty::Ref { def: split_def, mutable: true };
        let borrowed = self.temp(borrowed_ty);
        self.assign(borrowed, Rvalue::Borrow(Place { local: iter_local, projections: Vec::new() }));
        let part = self.temp(part_ty);
        // A predicate iterator answers through its own intrinsic: the walk
        // decodes each char and calls the predicate, where `Split` compares
        // one separator byte.
        let intrinsic = match self.store.prelude {
            Some(prelude) if prelude.split_by == split_def => Intrinsic::SplitPredNext,
            Some(prelude) if prelude.lines == split_def => Intrinsic::LinesNext,
            _ => Intrinsic::SplitNext,
        };
        self.assign(
            part,
            Rvalue::Call { callee: Callee::Intrinsic(intrinsic), args: vec![Operand::Copy(borrowed)] },
        );
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::OptionTag { value: Place::of(part), negated: false });
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let piece = self.temp(Ty::Str);
        self.assign(piece, Rvalue::OptionPayload(Place::of(part)));
        self.assign(Local(var), Rvalue::Use(Operand::Copy(piece)));
        // A loop body runs more than once: the temporaries its tail expression
        // built are this turn's, and go before the next turn begins.
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        Ok(Operand::Unit)
    }

    /// `for x in v` by value. The vector is moved into a loop local, so the loop
    /// owns the buffer and the body may hand each element out; when the loop ends —
    /// at the last element or at a `break` — the buffer goes back to the
    /// allocator, with no element glue, because every element has moved out.
    /// A map's block, read out of the place that holds the map: the struct's one
    /// word is the runtime's address for the table.
    fn map_block(&mut self, place: &TPlace, ty: Ty) -> Operand {
        let temp = self.temp(ty);
        self.assign(temp, Rvalue::Read(self.place(place)));
        Operand::Copy(temp)
    }

    /// The same for the expression form a method's receiver takes.
    fn map_block_expr(&mut self, expr: &TExpr) -> Result<Operand, ()> {
        match &expr.kind {
            TExprKind::MapIter { map, map_ty: ty } | TExprKind::BTreeIter { map, map_ty: ty, .. } => Ok(self.map_block(map, *ty)),
            TExprKind::BTreeSetIter { set, set_ty } | TExprKind::BTreeSetRange { set, set_ty, .. } => {
                Ok(self.map_block(set, *set_ty))
            }
            TExprKind::Read { place } => {
                let ty = self.mir.locals.get(place.local as usize).copied().unwrap_or(Ty::Unit);
                Ok(self.map_block(place, ty))
            }
            _ => {
                let value = self.lower_expr(expr)?;
                Ok(value)
            }
        }
    }

    /// `for (k, v) in &map`: one turn per full slot. The runtime answers the first
    /// full slot at or after an index and `usize::MAX` when there is none, so the
    /// loop is a walk over the table's own order — which is not rustc's order, and
    /// is why nothing may depend on it.
    fn lower_for_map(&mut self, key_var: u32, value_var: u32, map: &TExpr, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        let block = self.map_block_expr(map)?;
        let usize_ty = Ty::Int(IntTy::Usize);
        let index = self.temp(usize_ty);
        self.assign(index, Rvalue::Use(Operand::Int(0, usize_ty)));
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let slot = self.temp(usize_ty);
        self.assign(
            slot,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::MapNext), args: vec![block.clone(), Operand::Copy(index)] },
        );
        let more = self.temp(Ty::Bool);
        self.assign(
            more,
            // The runtime answers `(size_t)-1` when the walk is over, which is
            // `-1` in the i64 an index is here.
            Rvalue::Binary(BinOp::Ne, Operand::Copy(slot), Operand::Int(-1, usize_ty)),
        );
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let key_ty = self.mir.locals.get(key_var as usize).copied().unwrap_or(Ty::Unit);
        let value_ty = self.mir.locals.get(value_var as usize).copied().unwrap_or(Ty::Unit);
        let key = self.temp(key_ty);
        self.assign(
            key,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::MapKeyAt), args: vec![block.clone(), Operand::Copy(slot)] },
        );
        self.assign(Local(key_var), Rvalue::Use(Operand::Copy(key)));
        let stored = self.temp(value_ty);
        self.assign(
            stored,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::MapValAt), args: vec![block, Operand::Copy(slot)] },
        );
        self.assign(Local(value_var), Rvalue::Use(Operand::Copy(stored)));
        // A loop body runs more than once: the temporaries its tail expression
        // built are this turn's, and go before the next turn begins.
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        // The next turn starts past the slot this one read, so a table with one
        // entry cannot answer it ten times.
        self.assign(
            index,
            Rvalue::Binary(BinOp::Add, Operand::Copy(slot), Operand::Int(1, usize_ty)),
        );
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        Ok(Operand::Unit)
    }

    /// `for item in &list`: one turn per node, front to back. The cursor is the
    /// node the turn reads — the front node first, then whatever the node's own
    /// `next` link says — and `0` is the end, which is how rustc's iterator ends
    /// too. Nothing here indexes: a linked list has no element at an index, and
    /// walking from the head on every turn would be the same chain read n times.
    fn lower_for_list(&mut self, var: u32, list: &TExpr, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        // The iterated place's own first word is the front node. The type checker
        // built this loop over a borrow of a local or a field, so the place is
        // where the `LinkedList` value lives and no address has to be formed.
        let cursor = self.temp(Ty::Int(IntTy::Usize));
        let place = match &list.kind {
            TExprKind::Borrow { place, .. } => {
                let mut place = place.clone();
                place.projections.push(TProjection::Field(0));
                self.place(&place)
            }
            _ => {
                let value = self.lower_expr(list)?;
                let local = self.temp(list.ty);
                self.assign(local, Rvalue::Use(value));
                Place { local, projections: vec![Projection::Deref, Projection::Field(0)] }
            }
        };
        self.assign(cursor, Rvalue::Read(place));
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let more = self.temp(Ty::Bool);
        self.assign(
            more,
            Rvalue::Binary(BinOp::Ne, Operand::Copy(cursor), Operand::Int(0, Ty::Int(IntTy::Usize))),
        );
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let node = self.temp(self.mir.locals.get(var as usize).copied().unwrap_or(Ty::Unit));
        self.assign(node, Rvalue::ListStep { cursor });
        self.assign(Local(var), Rvalue::Use(Operand::Copy(node)));
        // A loop body runs more than once: the temporaries its tail expression
        // built are this turn's, and go before the next turn begins.
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        Ok(Operand::Unit)
    }

    /// `for (k, v) in &btree`: one turn per entry in key order. The runtime
    /// answers the address at an index, or null past the end.
    fn lower_for_btree(&mut self, key_var: u32, value_var: u32, map: &TExpr, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        if !matches!(&map.kind, TExprKind::BTreeIter { .. }) {
            return self.lower_for_btree_value(key_var, value_var, map, label, body);
        }
        let block = self.map_block_expr(map)?;
        let usize_ty = Ty::Int(IntTy::Usize);
        let index = self.temp(usize_ty);
        self.assign(index, Rvalue::Use(Operand::Int(0, usize_ty)));
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let len = self.temp(usize_ty);
        self.assign(len, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeLen), args: vec![block.clone()] });
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let key_ty = self.mir.locals.get(key_var as usize).copied().unwrap_or(Ty::Unit);
        let value_ty = self.mir.locals.get(value_var as usize).copied().unwrap_or(Ty::Unit);
        let key = self.temp(key_ty);
        self.assign(
            key,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeKeyAt), args: vec![block.clone(), Operand::Copy(index)] },
        );
        self.assign(Local(key_var), Rvalue::Use(Operand::Copy(key)));
        let stored = self.temp(value_ty);
        self.assign(
            stored,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeValAt), args: vec![block, Operand::Copy(index)] },
        );
        self.assign(Local(value_var), Rvalue::Use(Operand::Copy(stored)));
        // A loop body runs more than once: the temporaries its tail expression
        // built are this turn's, and go before the next turn begins.
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, usize_ty)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        Ok(Operand::Unit)
    }

    /// `for (k, v) in map` by value: rustc's `IntoIterator for BTreeMap<K, V>`, one
    /// turn per entry in key order with both names moved out of the entry rather
    /// than borrowed from it. The table moves into a temporary of the loop's own
    /// and the walk takes each entry out of it, so a `String` key is given away
    /// exactly once; what the loop did not reach is still the table's and its
    /// release hands the rest back at the loop's end and on the way out of the
    /// frame.
    fn lower_for_btree_value(&mut self, key_var: u32, value_var: u32, map: &TExpr, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        let value = self.lower_expr(map)?;
        let map_local = self.temp(map.ty);
        self.assign(map_local, Rvalue::Use(value));
        self.set_flag(map_local, true);
        let map_place = busty_typeck::TPlace { local: map_local.0, projections: Vec::new() };
        let block = self.map_block(&map_place, map.ty);
        let usize_ty = Ty::Int(IntTy::Usize);
        let index = self.temp(usize_ty);
        self.assign(index, Rvalue::Use(Operand::Int(0, usize_ty)));
        let key_ty = self.mir.locals.get(key_var as usize).copied().unwrap_or(Ty::Unit);
        let value_ty = self.mir.locals.get(value_var as usize).copied().unwrap_or(Ty::Unit);
        let key_owns = releases_on_drop(self.store, key_ty);
        let value_owns = releases_on_drop(self.store, value_ty);
        self.scopes.push(Scope { locals: vec![map_local] });
        self.scopes.push(Scope { locals: vec![Local(key_var), Local(value_var)] });
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let len = self.temp(usize_ty);
        self.assign(len, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeLen), args: vec![block.clone()] });
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let key = self.temp(key_ty);
        self.assign(
            key,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeKeyTake), args: vec![block.clone(), Operand::Copy(index)] },
        );
        self.assign(Local(key_var), Rvalue::Use(Operand::Copy(key)));
        if key_owns {
            self.set_flag(Local(key_var), true);
        }
        let stored = self.temp(value_ty);
        self.assign(
            stored,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeValTake), args: vec![block, Operand::Copy(index)] },
        );
        self.assign(Local(value_var), Rvalue::Use(Operand::Copy(stored)));
        if value_owns {
            self.set_flag(Local(value_var), true);
        }
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() - 1 });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.drop_local(Local(key_var));
        self.drop_local(Local(value_var));
        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, usize_ty)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        self.drop_local(map_local);
        self.scopes.pop();
        self.scopes.pop();
        Ok(Operand::Unit)
    }

    /// `for v in &set` / `for v in set.range(a..b)`: one turn per value in key
    /// order, which for a set is its iteration order. The walk is the map's,
    /// with the value column dropped; a range's two ends are the index each
    /// bound's key would be inserted at, so the walk is the table's own binary
    /// search twice and then the same `key_at` steps.
    fn lower_for_btree_set(&mut self, var: u32, set: &TExpr, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        if !matches!(&set.kind, TExprKind::BTreeSetIter { .. } | TExprKind::BTreeSetRange { .. }) {
            return self.lower_for_btree_set_value(var, set, label, body);
        }
        let block = self.map_block_expr(set)?;
        let usize_ty = Ty::Int(IntTy::Usize);
        let (from, to, inclusive) = match &set.kind {
            TExprKind::BTreeSetRange { from, to, inclusive, .. } => (from.as_deref(), to.as_deref(), *inclusive),
            _ => (None, None, false),
        };
        // The bound keys, kept so the walk can give them back: a `String` bound
        // was moved into the range, so the call that ends the walk owes it, and
        // a `&str` bound is a borrow the table never owned (the release is a
        // no-op off the table's own ownership flag).
        let index = self.temp(usize_ty);
        let mut bounds: Vec<Operand> = Vec::new();
        match from {
            Some(from) => {
                let key = self.lower_expr(from)?;
                self.assign(index, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeBound), args: vec![block.clone(), key.clone(), Operand::Int(0, usize_ty)] });
                bounds.push(key);
            }
            None => self.assign(index, Rvalue::Use(Operand::Int(0, usize_ty))),
        }
        let stop = self.temp(usize_ty);
        match to {
            Some(to) => {
                let key = self.lower_expr(to)?;
                let after = if inclusive { 1 } else { 0 };
                self.assign(stop, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeBound), args: vec![block.clone(), key.clone(), Operand::Int(after, usize_ty)] });
                bounds.push(key);
            }
            None => self.assign(stop, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeLen), args: vec![block.clone()] }),
        }
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(stop)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let elem_ty = self.mir.locals.get(var as usize).copied().unwrap_or(Ty::Unit);
        let elem = self.temp(elem_ty);
        self.assign(
            elem,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeKeyAt), args: vec![block, Operand::Copy(index)] },
        );
        self.assign(Local(var), Rvalue::Use(Operand::Copy(elem)));
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, usize_ty)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        // The walk has ended, so the bounds it took come back: a `String` bound
        // was moved into the range, and the release is a no-op on a table that
        // owns nothing (a `&str` bound is a borrow).
        for key in bounds {
            let unit = self.temp(Ty::Unit);
            self.assign(unit, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeReleaseBound), args: vec![block.clone(), key] });
        }
        Ok(Operand::Unit)
    }

    /// `for v in set` by value: rustc's `IntoIterator for BTreeSet<T>`, one turn
    /// per element in key order with the element moved out of the table rather
    /// than borrowed from it. The table moves into a temporary of the loop's own,
    /// and the walk takes the key at its index out of that table, so a table that
    /// owns its keys gives each one away exactly once. What the loop did not reach
    /// — because the body left early — is still the table's, and the temporary's
    /// own release hands the rest back at the loop's end and on the way out of the
    /// frame.
    fn lower_for_btree_set_value(&mut self, var: u32, set: &TExpr, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        let value = self.lower_expr(set)?;
        let set_local = self.temp(set.ty);
        self.assign(set_local, Rvalue::Use(value));
        self.set_flag(set_local, true);
        let set_place = busty_typeck::TPlace { local: set_local.0, projections: Vec::new() };
        let block = self.map_block(&set_place, set.ty);
        let usize_ty = Ty::Int(IntTy::Usize);
        let index = self.temp(usize_ty);
        self.assign(index, Rvalue::Use(Operand::Int(0, usize_ty)));
        let bound = self.mir.locals.get(var as usize).copied().unwrap_or(Ty::Unit);
        let owns = releases_on_drop(self.store, bound);
        // The table itself is a binding of the loop's: a `return` out of the body
        // releases what the walk had not reached, and so does the end of the loop.
        self.scopes.push(Scope { locals: vec![set_local] });
        self.scopes.push(Scope { locals: vec![Local(var)] });
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let len = self.temp(usize_ty);
        self.assign(len, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeLen), args: vec![block.clone()] });
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let elem = self.temp(bound);
        self.assign(
            elem,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::BTreeKeyTake), args: vec![block, Operand::Copy(index)] },
        );
        self.assign(Local(var), Rvalue::Use(Operand::Copy(elem)));
        if owns {
            self.set_flag(Local(var), true);
        }
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() - 1 });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.drop_local(Local(var));
        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, usize_ty)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        self.drop_local(set_local);
        self.scopes.pop();
        self.scopes.pop();
        Ok(Operand::Unit)
    }

    /// The ring's block out of an expression: the value behind the borrow a
    /// `&VecDeque` receiver is, read at the deque's own type. A `Read` place
    /// already carries the dereference the checker put there.
    fn deque_block_expr(&mut self, expr: &TExpr) -> Result<Operand, ()> {
        match (&expr.kind, expr.ty) {
            (TExprKind::Read { place }, Ty::Adt(def)) => Ok(self.map_block(place, Ty::Adt(def))),
            (TExprKind::Local(local), Ty::Adt(def)) => {
                Ok(self.map_block(&busty_typeck::TPlace { local: *local, projections: Vec::new() }, Ty::Adt(def)))
            }
            _ => self.lower_expr(expr),
        }
    }

    /// `for v in &deque`: one turn per element, front to back. The walk is the
    /// runtime's logical index — `busty_deque_at` maps it through the ring's
    /// head — so a wrapped ring is walked in order and nothing here knows the
    /// capacity.
    fn lower_for_deque(&mut self, var: u32, deque: &TExpr, label: Option<String>, body: &TBlock, by_value: bool) -> Result<Operand, ()> {
        if by_value {
            return self.lower_for_deque_value(var, deque, label, body);
        }
        let block = self.deque_block_expr(deque)?;
        let usize_ty = Ty::Int(IntTy::Usize);
        let index = self.temp(usize_ty);
        self.assign(index, Rvalue::Use(Operand::Int(0, usize_ty)));
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let len = self.temp(usize_ty);
        self.assign(len, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::DequeLen), args: vec![block.clone()] });
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let var_ty = self.mir.locals.get(var as usize).copied().unwrap_or(Ty::Unit);
        let elem = self.temp(var_ty);
        self.assign(
            elem,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::DequeAt), args: vec![block, Operand::Copy(index)] },
        );
        self.assign(Local(var), Rvalue::Use(Operand::Copy(elem)));
        // A loop body runs more than once: the temporaries its tail expression
        // built are this turn's, and go before the next turn begins.
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, usize_ty)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        Ok(Operand::Unit)
    }

    /// `for v in deque` by value: rustc's `IntoIterator for VecDeque<T>`, one turn
    /// per element front to back. The ring moves into a temporary of the loop's own
    /// and each turn loads the element at the runtime's logical index — so a
    /// wrapped ring is walked in order and nothing here knows the capacity. An
    /// element in the ring owns nothing, so the copy is the whole of what the
    /// binding takes; the ring itself is released exactly once, at the loop's end
    /// and on the way out of the frame.
    fn lower_for_deque_value(&mut self, var: u32, deque: &TExpr, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        let value = self.lower_expr(deque)?;
        let deque_local = self.temp(deque.ty);
        self.assign(deque_local, Rvalue::Use(value));
        self.set_flag(deque_local, true);
        let ring = TExpr { ty: deque.ty, span: deque.span, kind: TExprKind::Local(deque_local.0) };
        let block = self.deque_block_expr(&ring)?;
        let usize_ty = Ty::Int(IntTy::Usize);
        let index = self.temp(usize_ty);
        self.assign(index, Rvalue::Use(Operand::Int(0, usize_ty)));
        self.scopes.push(Scope { locals: vec![deque_local] });
        self.scopes.push(Scope { locals: vec![Local(var)] });
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let len = self.temp(usize_ty);
        self.assign(len, Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::DequeLen), args: vec![block.clone()] });
        let more = self.temp(Ty::Bool);
        self.assign(more, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(more), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let var_ty = self.mir.locals.get(var as usize).copied().unwrap_or(Ty::Unit);
        let elem = self.temp(var_ty);
        self.assign(
            elem,
            Rvalue::Call { callee: Callee::Intrinsic(Intrinsic::DequeTake), args: vec![block, Operand::Copy(index)] },
        );
        self.assign(Local(var), Rvalue::Use(Operand::Copy(elem)));
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() - 1 });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        self.drop_local(Local(var));
        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, usize_ty)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        self.drop_local(deque_local);
        self.scopes.pop();
        self.scopes.pop();
        Ok(Operand::Unit)
    }

    fn lower_for_vec(&mut self, var: busty_typeck::LocalId, vec: &TExpr, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        let value = self.lower_expr(vec)?;
        let vec_local = self.temp(vec.ty);
        self.assign(vec_local, Rvalue::Use(value));
        let vec_place = Place { local: vec_local, projections: Vec::new() };
        let usize_ty = Ty::Int(IntTy::Usize);
        let index = self.temp(usize_ty);
        self.assign(index, Rvalue::Use(Operand::Int(0, usize_ty)));
        let len = self.temp(usize_ty);
        self.assign(len, Rvalue::Len(vec_place.clone()));
        // How many elements left the vector for the loop's binding. The element is
        // copied out of the buffer, which does not empty the slot it came from, so
        // the count — not the buffer — is what says where the untouched tail
        // begins; releasing from anywhere else would release a value that already
        // went.
        let taken = self.temp(usize_ty);
        self.assign(taken, Rvalue::Use(Operand::Int(0, usize_ty)));
        // A `return` out of the loop body leaves before the release below runs, so
        // the loop's copy of the vector joins the frame's drops for as long as the
        // body is being lowered, with that count as its cursor. The release zeroes
        // the words it frees, so a later drop of the same slot finds nothing.
        let release = VecRelease { local: vec_local, from: Some(taken) };
        self.temp_releases.push(release.clone());
        self.drops.push(release);
        // The turn's binding is a binding like any other: each turn's value is
        // released at the end of that turn, before the next index is read. It lives
        // in a scope of the loop's own so that a `break` or a `continue` out of the
        // body releases it too, at the same point in the order.
        self.scopes.push(Scope { locals: vec![Local(var)] });
        let bound = self.mir.locals.get(var as usize).copied().unwrap_or(Ty::Unit);
        let owns = releases_on_drop(self.store, bound);
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let cond = self.temp(Ty::Bool);
        self.assign(cond, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(len)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(cond), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let element = self.temp(bound);
        self.assign(element, Rvalue::Index { base: vec_place.clone(), index: Operand::Copy(index) });
        let taken_now = self.temp(usize_ty);
        self.assign(taken_now, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, usize_ty)));
        self.assign(taken, Rvalue::Use(Operand::Copy(taken_now)));
        self.assign(Local(var), Rvalue::Use(Operand::Copy(element)));
        if owns {
            self.set_flag(Local(var), true);
        }
        let temps = self.temps.len();
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth: self.scopes.len() - 1 });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            // A loop body runs more than once: its tail expression's temporaries
            // are this turn's.
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        // The turn's value goes before the counter does: a body that ended without
        // leaving it bound to something else releases it here, and the `continue`
        // path arrives through `drop_down_to` with the flag already cleared.
        self.drop_local(Local(var));
        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, Ty::Int(IntTy::Usize))));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        // Whatever the loop did not take — nothing, when it ran to the end — is
        // still the vector's, and rustc releases it with the buffer.
        let cursor = self.release_from(&vec_place, Some(taken));
        self.emit(Statement::DropVec { base: vec_place, from: cursor });
        self.scopes.pop();
        self.drops.pop();
        Ok(Operand::Unit)
    }

    /// `for x in array` by value: the array into a binding of the loop's own, then
    /// one element per turn in declaration order, taken the way rustc's
    /// `IntoIterator for [T; N]` takes them. An element the loop did not reach —
    /// because the body left early — is still the array's, and goes at the cursor
    /// the same walk keeps for the vector case.
    ///
    /// The array is copied into a temporary even when the program only read it:
    /// the binding the walk hands each turn owns that element from then on, and an
    /// array the program still names must not be dropped over an element two
    /// bindings would then both own.
    fn lower_for_array(&mut self, var: busty_typeck::LocalId, array: &TExpr, label: Option<String>, body: &TBlock) -> Result<Operand, ()> {
        let value = self.lower_expr(array)?;
        let array_local = self.temp(array.ty);
        self.assign(array_local, Rvalue::Use(value));
        let array_place = Place { local: array_local, projections: Vec::new() };
        let bound = self.mir.locals.get(var as usize).copied().unwrap_or(Ty::Unit);
        let owns = releases_on_drop(self.store, bound);
        let usize_ty = Ty::Int(IntTy::Usize);
        let index = self.temp(usize_ty);
        self.assign(index, Rvalue::Use(Operand::Int(0, usize_ty)));
        let Ty::Array { len, .. } = array.ty else { return Err(()) };
        let length = self.temp(usize_ty);
        self.assign(length, Rvalue::Use(Operand::Int(len as i128, usize_ty)));
        // How many elements left the array for the loop's binding: the release at the
        // end of the loop starts there, and so does a `return` out of the body.
        let taken = self.temp(usize_ty);
        self.assign(taken, Rvalue::Use(Operand::Int(0, usize_ty)));
        if owns {
            let release = VecRelease { local: array_local, from: Some(taken) };
            self.temp_releases.push(release.clone());
            self.drops.push(release);
            self.scopes.push(Scope { locals: vec![Local(var)] });
        }
        let head = self.new_block();
        let body_bb = self.new_block();
        let step = self.new_block();
        let exit = self.new_block();
        self.terminate(Terminator::Goto(head));
        self.switch_to(head);
        let cond = self.temp(Ty::Bool);
        self.assign(cond, Rvalue::Binary(BinOp::Lt, Operand::Copy(index), Operand::Copy(length)));
        self.terminate(Terminator::Switch { cond: Operand::Copy(cond), then_bb: body_bb, else_bb: exit });
        self.switch_to(body_bb);
        let element = self.temp(bound);
        self.assign(element, Rvalue::Index { base: array_place.clone(), index: Operand::Copy(index) });
        let taken_now = self.temp(usize_ty);
        self.assign(taken_now, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, usize_ty)));
        self.assign(taken, Rvalue::Use(Operand::Copy(taken_now)));
        self.assign(Local(var), Rvalue::Use(Operand::Copy(element)));
        if owns {
            self.set_flag(Local(var), true);
        }
        let temps = self.temps.len();
        // A `break` or a `continue` leaves the turn's binding behind, so it goes
        // with the loop's own scope — the scope the binding was opened in, which is
        // the one this depth names.
        let depth = self.scopes.len() - usize::from(owns);
        self.loops.push(LoopTarget { label: label.clone(), head: step, exit, depth });
        self.lower_block(body, None)?;
        self.loops.pop();
        if self.open {
            self.flush_temps_since(temps);
            self.terminate(Terminator::Goto(step));
        }
        self.switch_to(step);
        if owns {
            self.drop_local(Local(var));
        }
        self.assign(index, Rvalue::Binary(BinOp::Add, Operand::Copy(index), Operand::Int(1, usize_ty)));
        self.terminate(Terminator::Goto(head));
        self.switch_to(exit);
        if owns {
            let cursor = self.release_from(&array_place, Some(taken));
            self.emit(Statement::DropArray { base: array_place, from: cursor });
            self.scopes.pop();
            self.drops.pop();
        }
        Ok(Operand::Unit)
    }

    /// `match`, lowered to a chain of tests over one copy of the scrutinee: each
    /// arm's pattern becomes a comparison against the tag or the literal, and the
    /// arm's bindings are read out of the scrutinee's place. A `_` or a binding
    /// covers the rest and ends the chain.
    fn lower_match(&mut self, expr: &TExpr, scrutinee: &TExpr, arms: &[TArm]) -> Result<Operand, ()> {
        // One copy of the scrutinee: every arm reads that value, and it is
        // evaluated once. A match whose arms only read leaves its scrutinee where
        // it is — rustc marks the value moved only for an arm that binds a
        // `Copy`-less payload by value, and a wildcard, a tag-only arm or a
        // `Some(x)` over a `u64` leaves the owner's own scope to drop it, in that
        // scope's order.
        let moved_out = arms.iter().any(|arm| self.pattern_takes_payload(&arm.pattern));
        // A pattern that takes no owning value out of its scrutinee only reads or
        // borrows it, so the place the scrutinee names is the place the pattern
        // matches — rustc's rule, and the reason a `ref` binding into it has the
        // field's own address rather than a copy's. A copy here is not a wrong
        // answer only when nothing can tell: a `&mut` wrote the copy and left the
        // field alone, and a `ref` that outlived the statement named storage the
        // copy's release had already freed.
        let borrows = arms.iter().any(|arm| pattern_borrows(&arm.pattern));
        // A value taken out of a place and a value read from one name the same
        // storage, so a pattern that borrows matches it in both spellings: a
        // `Some(ref v)` over an option whose payload owns something is read as a
        // move, and the borrow has to be of the field rather than of a copy the
        // statement would release.
        let read_place = match (&scrutinee.kind, borrows) {
            (TExprKind::Read { place } | TExprKind::Move { place }, true) => Some(self.place(place)),
            _ => None,
        };
        let reads_only = matches!(scrutinee.kind, TExprKind::Local(_)) && !moved_out;
        let (scrutinee_local, own_temp) = match (&scrutinee.kind, reads_only, &read_place) {
            (_, _, Some(place)) => (place.local, false),
            (TExprKind::Local(local), true, _) => (Local(*local), false),
            _ => match self.lower_expr(scrutinee)? {
                Operand::Copy(local) => (local, true),
                value => {
                    let temp = self.temp(scrutinee.ty);
                    self.assign(temp, Rvalue::Use(value));
                    (temp, true)
                }
            },
        };
        // A `Read` place lowers to a temp holding a copy of the value's words, and
        // the place still owns what those words name: releasing the copy would free
        // a buffer the place's own scope frees again. `match h.s { _ => … }` then
        // `println!("{}", h.s)` freed the field's buffer here and printed a freed
        // one — the arm took nothing, so nothing but the field was ever the owner.
        let own_temp = own_temp && !matches!(scrutinee.kind, TExprKind::Read { .. });
        // A call-shaped scrutinee is a temporary of the enclosing statement, and an
        // arm that only reads leaves the whole of it in that temporary — `bytes: _`
        // frees nothing at all. rustc releases it at the end of the statement, after
        // the arms have run, which is what a deferred temporary is: an arm that
        // diverges releases it on the way out, and the statement's end releases it
        // once. Nothing takes an owning value out of it by value here, so the drop
        // cannot free what a binding already owns.
        if own_temp && !moved_out {
            self.defer_temp_drop(scrutinee_local);
        }
        // A reference scrutinee is read through itself before the patterns see it:
        // `match self` inside an `&self` method compares the tag of the value the
        // receiver points at, not the pointer. A `&Option<T>` is a `RefTo` row, and
        // its payload is where a `Some` binding by reference takes its address, so
        // that row is walked too — the option rvalues read through the operand's
        // own type and ignore this projection, which is why it was not needed until
        // a payload was borrowed rather than copied. Each arm asks its own pattern
        // for that depth, because a written `&` names its layer itself and reading
        // the scrutinee through every layer first would match one layer too deep.
        // A payload taken out of a place is a move: the place no longer holds it,
        // so the scope that owns the place does not release it a second time.
        // rustc's `match s.inner { Some(x) => .. }` leaves `s.inner` empty — for
        // the arm that takes the payload by value, and only for that arm. An arm
        // whose binding copies a `Copy` payload, or that holds the payload's
        // address, moves nothing and the field keeps its value.
        let moved_from = match (&scrutinee.kind, &scrutinee.ty) {
            (TExprKind::Read { place }, Ty::Option { elem }) => Some((self.place(place), *elem)),
            _ => None,
        };
        let dest = self.temp(expr.ty);
        let join = self.new_block();
        let mut arm_blocks = Vec::with_capacity(arms.len());
        for _ in arms {
            arm_blocks.push(self.new_block());
        }
        // Where a failed test goes: the next arm's own test, and for the last
        // arm the block that is unreachable in a program the checker passed.
        let mut arm_entries: Vec<Bb> = Vec::with_capacity(arms.len());
        let fallthrough = self.new_block();

        // Each arm is a test and the bindings its pattern makes on the way to the
        // arm's body. An or-pattern is several such paths into one body, which is
        // why the test and the binding walk are one lowering rather than two. A
        // scrutinee that diverged leaves the block closed: nothing is tested then,
        // and the arms below are laid out without a path into them.
        if self.open {
            let mut entry = self.current;
            for (arm, block) in arms.iter().zip(arm_blocks.iter().copied()) {
                self.switch_to(entry);
                let next = self.new_block();
                arm_entries.push(next);
                let through = scrutinee_derefs(self.store, scrutinee.ty, &arm.pattern);
                let place = match &read_place {
                    Some(at) => {
                        let mut at = at.clone();
                        at.projections.extend(through);
                        at
                    }
                    None => Place { local: scrutinee_local, projections: through },
                };
                self.lower_pattern(&arm.pattern, &place, block, next)?;
                entry = next;
            }
            self.switch_to(entry);
            // No pattern covered this value — the checker refused that, so this
            // block cannot be reached by a program that got this far.
            self.terminate(Terminator::Goto(fallthrough));
        }

        for (index, (arm, block)) in arms.iter().zip(arm_blocks.iter().copied()).enumerate() {
            self.switch_to(block);
            // An arm's bindings are locals of the arm: a payload it binds and does
            // not move out of is dropped where the arm ends, exactly as rustc has
            // it (`Slot::Full(n) => …` drops `n`).
            self.scopes.push(Scope { locals: Vec::new() });
            // The bindings were made on the path into this block, one path per
            // alternative of an or-pattern; the arm's scope owns them from here.
            if let Some(scope) = self.scopes.last_mut() {
                scope.locals.extend(busty_typeck::pattern_locals(&arm.pattern).into_iter().map(Local));
            }
            // `p if cond`: the pattern matched, and the guard decides whether this
            // is the arm that runs. False is not the pattern-did-not-match edge —
            // the bindings are already made — so it goes to the next arm's own
            // test, and the scrutinee keeps the value the next arm will match.
            //
            // The bindings this arm made are handed back on that edge before the
            // next arm tests the value: a `Some(x) if …` bound a copy of the
            // payload, and the arm that follows binds a second copy of the same
            // payload out of the scrutinee, so leaving both copies owned reached the
            // frame's exit with one buffer in two hands — the shape that aborted
            // `match s.v { Some(x) if x.len() > 100 => …, Some(x) => x }` with
            // `free(): double free detected`.
            if let Some(guard) = &arm.guard {
                let temps = self.temps.len();
                let cond = self.lower_expr(guard)?;
                self.flush_temps_since(temps);
                if self.open {
                    let taken = self.new_block();
                    let untaken = self.new_block();
                    let next = arm_entries.get(index).copied().unwrap_or(fallthrough);
                    self.terminate(Terminator::Switch { cond, then_bb: taken, else_bb: untaken });
                    self.switch_to(untaken);
                    self.give_back_innermost_scope();
                    self.terminate(Terminator::Goto(next));
                    self.switch_to(taken);
                }
            }
            if let Some((place, elem)) = &moved_from {
                if self.pattern_takes_payload(&arm.pattern) {
                    let empty = self.temp(Ty::Option { elem: *elem });
                    self.assign(empty, Rvalue::OptionNone { elem: *elem });
                    self.emit(Statement::Store { place: place.clone(), value: Operand::Copy(empty) });
                }
            }
            let value = self.lower_expr(&arm.body)?;
            if self.open {
                self.assign(dest, Rvalue::Use(value));
            }
            self.drop_scope();
            if self.open {
                self.terminate(Terminator::Goto(join));
            }
        }
        self.switch_to(fallthrough);
        self.terminate(Terminator::Unreachable);
        self.switch_to(join);
        Ok(Operand::Copy(dest))
    }

    /// Lower one pattern so that control reaches `on_match` exactly where it
    /// matched and `on_fail` where it did not, with the pattern's bindings
    /// assigned on every path into `on_match`. The block the builder is on when
    /// this is called is the pattern's entry; on return it is on `on_fail`.
    ///
    /// An or-pattern is a chain of blocks — one entry per alternative, each
    /// alternative's own test, its failure starting the next — so a body written
    /// once runs for whichever alternative matched, and `Some(A | B)` is the same
    /// chain one level down, over the local the payload was read into.
    fn lower_pattern(&mut self, pattern: &TPat, place: &Place, on_match: Bb, on_fail: Bb) -> Result<(), ()> {
        match pattern {
            TPat::Or(alternatives) => {
                let mut entry = self.current;
                for (index, alternative) in alternatives.iter().enumerate() {
                    let next = match index + 1 == alternatives.len() {
                        true => on_fail,
                        false => self.new_block(),
                    };
                    self.switch_to(entry);
                    self.lower_pattern(alternative, place, on_match, next)?;
                    entry = next;
                }
                self.switch_to(on_fail);
                Ok(())
            }
            // `&P`: the pointee is read out of the reference into a local, and `P`
            // is matched against that local — an always-matching step, so there is
            // no test and the failure edge is unreachable until the inner pattern
            // makes one. The read is a copy, which the checker's `Copy` requirement
            // makes a copy rather than a second owner.
            TPat::RefDeref { local, inner, .. } => {
                // The place is the value the pattern matches, and a written `&`
                // names one layer of it: the read is one dereference, whether the
                // scrutinee arrived unpeeled (a written `&` is never read through
                // by the binding mode, see `scrutinee_derefs`) or is a reference
                // inside a value — a `Some(&b)` payload, a tuple element. A
                // pointee with drop glue is matched where it lives: copying the
                // whole value out of the borrow would give its owning fields two
                // owners, and the pattern only takes the fields it names.
                let mut projections = place.projections.clone();
                projections.push(Projection::Deref);
                let pointee_place = Place { local: place.local, projections };
                let held_ty = self.mir.locals.get(*local as usize).copied().unwrap_or(Ty::Unit);
                if releases_on_drop(self.store, held_ty) {
                    self.lower_pattern(inner, &pointee_place, on_match, on_fail)?;
                } else {
                    self.assign(Local(*local), Rvalue::Read(pointee_place));
                    let held = Place { local: Local(*local), projections: Vec::new() };
                    self.lower_pattern(inner, &held, on_match, on_fail)?;
                }
                Ok(())
            }
            // `x @ P`: `P`'s tests are what decide whether the value matches — the
            // binding adds none — and `P`'s bindings are read out of the place
            // before the name is copied, because that copy is what empties the
            // place a name bound first would leave empty. A `P` that takes an
            // owning part out of the value is refused by the checker, so every
            // read here copies words the name then becomes the only owner of.
            TPat::At { local, inner } => {
                let after = self.new_block();
                self.lower_pattern(inner, place, after, on_fail)?;
                self.switch_to(after);
                // The name holds the value `P` matched, wherever the place says
                // that value lives: a place with projections is a field, and
                // reading the local under it would bind the struct around it.
                let value = match place.projections.is_empty() {
                    true => Rvalue::Use(Operand::Copy(place.local)),
                    false => Rvalue::Read(place.clone()),
                };
                self.assign(Local(*local), value);
                let ty = self.mir.locals.get(*local as usize).copied().unwrap_or(Ty::Unit);
                if releases_on_drop(self.store, ty) {
                    self.set_flag(Local(*local), true);
                }
                self.empty_moved_place(place, ty);
                self.terminate(Terminator::Goto(on_match));
                self.switch_to(on_fail);
                Ok(())
            }
            // `Some(A | B)`: the payload is read out of the option into a local and
            // the nested pattern is matched against that local, so the value has
            // one owner and the alternatives have a place to be compared in.
            TPat::OptionNested { payload, inner, by_ref, .. } => {
                let matched = self.new_block();
                let Some(cond) = self.pattern_test(pattern, place) else { return Err(()) };
                self.terminate(Terminator::Switch { cond, then_bb: matched, else_bb: on_fail });
                self.switch_to(matched);
                // Read through a reference the payload is its address: the local
                // holds the borrow and the nested pattern walks it, so nothing here
                // owns what the option behind the reference still owns. A copy would
                // be a second owner, and the arm's end would free it.
                let value = match by_ref {
                    true => Rvalue::Borrow(option_payload_place(place)),
                    false => Rvalue::OptionPayload(place.clone()),
                };
                // Every test in the payload's own pattern, asked against a temp
                // read of the payload and before any binding takes it: a refused
                // inner test must leave the option whole for the arm after this one.
                {
                    let payload_ty = self.mir.locals.get(*payload as usize).copied().unwrap_or(Ty::Unit);
                    let held = self.temp(payload_ty);
                    let watched = match by_ref {
                        true => Rvalue::Borrow(option_payload_place(place)),
                        false => Rvalue::OptionPayload(place.clone()),
                    };
                    self.assign(held, watched);
                    // A payload read by reference is tested through the borrow it
                    // is: the temp holds the payload's address, and `0..=7` there
                    // compares the byte rather than the pointer.
                    let through = match by_ref {
                        true => vec![Projection::Deref],
                        false => Vec::new(),
                    };
                    let held_place = Place { local: held, projections: through };
                    if let Some(cond) = self.pattern_tests_deep(inner, &held_place) {
                        let passed = self.new_block();
                        self.terminate(Terminator::Switch { cond, then_bb: passed, else_bb: on_fail });
                        self.switch_to(passed);
                    }
                }
                self.assign(Local(*payload), value);
                let through = match by_ref {
                    true => vec![Projection::Deref],
                    false => Vec::new(),
                };
                let payload_place = Place { local: Local(*payload), projections: through };
                // A payload read by copy has the same buffers as the option it came
                // out of, so the option's own slot has to give them up or the arm
                // frees both copies: `Some((a, b))` over `Option<(String, String)>`
                // printed its line and then freed both buffers twice. That happens on
                // the arm's **success** edge and never before the inner pattern has
                // matched: an inner test that fails hands the value on to the next
                // arm, and emptying the option here would hand that arm an empty
                // buffer instead of the value it names.
                if *by_ref {
                    self.lower_pattern(inner, &payload_place, on_match, on_fail)?;
                    self.switch_to(on_fail);
                    return Ok(());
                }
                let taken = self.new_block();
                self.lower_pattern(inner, &payload_place, taken, on_fail)?;
                self.switch_to(taken);
                let payload_ty = self.mir.locals.get(*payload as usize).copied().unwrap_or(Ty::Unit);
                self.empty_buffers_at(&option_payload_place(place), payload_ty);
                if !pattern_moves_owned(self.store, &self.mir.locals, inner)
                    && (owns_something(self.store, payload_ty) || owns_buffer(payload_ty))
                {
                    self.set_flag(Local(*payload), true);
                }
                self.terminate(Terminator::Goto(on_match));
                // The failure edge is the caller's, and it is still open: every
                // test above branched into it, and a `let … else` lowers its clause
                // in this block. Leaving the builder on `taken` — the block already
                // terminated — put the clause in a block nothing branched to and
                // left the fail block with no terminator, which the verifier
                // reports as `MIR block N has no terminator` for `let Some(0..=9) =
                // o else { … }`.
                self.switch_to(on_fail);
                Ok(())
            }
            _ => {
                let matched = self.new_block();
                // Every test in the tree, at every depth, before any binding: a test
                // reads the value and takes nothing, so running them all first is
                // free — and it is what keeps a refused arm from having moved a value
                // the arm after it reads. `match (String::from("x"), 8) { (s, 7) =>
                // .., (s, _) => .. }` printed an empty `s` because the binding ran
                // before the literal's test.
                match self.pattern_tests_deep(pattern, place) {
                    // Covers everything: no test, straight to the bindings.
                    None => self.terminate(Terminator::Goto(matched)),
                    Some(cond) => self.terminate(Terminator::Switch { cond, then_bb: matched, else_bb: on_fail }),
                }
                self.switch_to(matched);
                self.bind_pattern(pattern, place)?;
                // `Ok((a, b))`: each field whose pattern has structure is read into
                // its local and matched against it, one block per field, so a
                // pattern is a tree at every depth rather than one level deep.
                let nested: &[busty_typeck::VariantField] = match pattern {
                    TPat::Variant { nested, .. } => nested,
                    _ => &[],
                };
                if nested.is_empty() {
                    self.terminate(Terminator::Goto(on_match));
                    self.switch_to(on_fail);
                    return Ok(());
                }
                for (index, field) in nested.iter().enumerate() {
                    let next = if index + 1 == nested.len() { on_match } else { self.new_block() };
                    let mut projections = place.projections.clone();
                    projections.push(Projection::Field(field.slot));
                    let field_place = Place { local: place.local, projections };
                    // A field whose own pattern takes nothing owned out of it is
                    // matched where it is: the copy was only ever a place for the
                    // inner pattern to stand on, and a `ref` or a `ref mut` inside
                    // it named that copy rather than the field. A pattern that does
                    // move an owning value out keeps the copy, whose release the
                    // binding takes over.
                    let in_place = pattern_borrows(&field.inner);
                    let inner_place = match in_place {
                        true => field_place,
                        false => {
                            // The nested pattern stands on a place of the field's
                            // own type. The binding local holds what the mode lends
                            // a name, and behind a reference that is a borrow — a
                            // copy of the field read into it would be tested as a
                            // pointer — so the copy goes to a temp whenever the two
                            // types differ.
                            let test_ty = self.pattern_test_ty(field);
                            let holder = match self.mir.locals.get(field.local as usize).copied() == Some(test_ty) {
                                true => Local(field.local),
                                false => self.temp(test_ty),
                            };
                            self.assign(holder, Rvalue::Read(field_place.clone()));
                            self.empty_moved_place(&field_place, field.ty);
                            Place { local: holder, projections: Vec::new() }
                        }
                    };
                    self.lower_pattern(&field.inner, &inner_place, next, on_fail)?;
                    if index + 1 < nested.len() {
                        self.switch_to(next);
                    }
                }
                self.switch_to(on_fail);
                Ok(())
            }
        }
    }

    /// The test one pattern makes against the value in `place`, emitted into the
    /// current block: the operand that is true where the pattern matches, or
    /// `None` for a pattern that covers everything. An or-pattern's test is the
    /// disjunction of its alternatives', which is a `bool` `|` and not a `||`:
    /// both sides are a read of the same place and neither can fail.
    /// Two tests as one: neither side can fail, so the conjunction is a `bool`
    /// `&` rather than a branch.
    fn both_tests(&mut self, left: Option<Operand>, right: Option<Operand>) -> Option<Operand> {
        match (left, right) {
            (None, right) => right,
            (left, None) => left,
            (Some(left), Some(right)) => {
                let both = self.temp(Ty::Bool);
                self.assign(both, Rvalue::Binary(BinOp::BitAnd, left, right));
                Some(Operand::Copy(both))
            }
        }
    }

    /// Every test a pattern makes, at every depth, against the value in `place` —
    /// a read of the value, never a move, so all of them can be asked before any of
    /// the pattern's bindings run. `None` when nothing in the tree can fail.
    ///
    /// A field's test is the one this exists for: a variant, a struct or a tuple
    /// binds its fields and *then* tested them, so a refuted field left the binding
    /// holding a value it had already moved out of the scrutinee.
    fn pattern_tests_deep(&mut self, pattern: &TPat, place: &Place) -> Option<Operand> {
        let mut cond = self.pattern_test(pattern, place);
        match pattern {
            TPat::Variant { nested, .. } => {
                for field in nested {
                    // Read the field into a temp and test *that*: a test reads one
                    // operand, and an operand is a whole local here, so a place with
                    // projections is not one. The read is the copy the binding walk
                    // makes for the same field, and this temp is never dropped — the
                    // scrutinee keeps the value until a bind takes it. A field the
                    // binding walk leaves in place — one whose pattern reads through
                    // a reference — is tested in place too: its local holds a
                    // borrow, and a test of the copy would compare the pointer.
                    let mut projections = place.projections.clone();
                    projections.push(Projection::Field(field.slot));
                    let field_place = Place { local: place.local, projections };
                    let extra = match pattern_borrows(&field.inner) {
                        true => self.pattern_tests_deep(&field.inner, &field_place),
                        false => {
                            // The temp is the field's own type: `field.local` holds
                            // what the binding mode lends a name, which behind a
                            // reference is a borrow, and a copy of the field read
                            // into it would be tested as a pointer. Where the two
                            // agree — a field matched by value — the local's type is
                            // the settled one, and the checker's own copy of the
                            // field type may still be an integer literal's variable.
                            let held_ty = self.pattern_test_ty(field);
                            let held = self.temp(held_ty);
                            self.assign(held, Rvalue::Read(field_place));
                            let held_place = Place { local: held, projections: Vec::new() };
                            self.pattern_tests_deep(&field.inner, &held_place)
                        }
                    };
                    cond = self.both_tests(cond, extra);
                }
            }
            // A reference pattern always matches; its inner pattern's tests are made
            // against the pointee, read into a temp for the same reason. The temp is
            // the pointee's own size — the `local` the checker declared for this
            // pattern, which is the pointee — and not the reference's: reading a
            // twelve-byte tuple through an eight-byte temp wrote past it.
            TPat::RefDeref { local, inner, .. } => {
                let mut projections = place.projections.clone();
                projections.push(Projection::Deref);
                let pointee = Place { local: place.local, projections };
                let held_ty = self.mir.locals.get(*local as usize).copied().unwrap_or(Ty::Unit);
                if releases_on_drop(self.store, held_ty) {
                    let extra = self.pattern_tests_deep(inner, &pointee);
                    cond = self.both_tests(cond, extra);
                } else {
                    let held = self.temp(held_ty);
                    self.assign(held, Rvalue::Read(pointee));
                    let held_place = Place { local: held, projections: Vec::new() };
                    let extra = self.pattern_tests_deep(inner, &held_place);
                    cond = self.both_tests(cond, extra);
                }
            }
            // `x @ P`: the bound name adds no test of its own, so every test is
            // `P`'s, made against the value itself.
            TPat::At { inner, .. } => {
                let extra = self.pattern_tests_deep(inner, place);
                cond = self.both_tests(cond, extra);
            }
            _ => {}
        }
        cond
    }

    fn pattern_test(&mut self, pattern: &TPat, place: &Place) -> Option<Operand> {
        // A reference pattern always matches: its test is the inner pattern's,
        // made against the value read out of the reference, which `lower_pattern`
        // does after this call.
        if matches!(pattern, TPat::Wild | TPat::Bind(_) | TPat::RefDeref { .. }) {
            return None;
        }
        // A slice pattern the type already answered has no test either, and
        // neither has `[..]`, which matches every length.
        if matches!(
            pattern,
            TPat::Slice { test: SliceTest::Always, .. } | TPat::Slice { test: SliceTest::AtLeast(0), .. }
        ) {
            return None;
        }
        let yes = self.temp(Ty::Bool);
        match pattern {
            TPat::Wild | TPat::Bind(_) | TPat::RefDeref { .. } => return None,
            // A shape with one variant — a struct, or an enum that has only the
            // one — has nothing to tell apart, so there is no test.
            TPat::Variant { tagged: false, .. } => return None,
            TPat::Variant { tag, .. } => {
                // The comparison is against the tag value the variant carries —
                // its declared discriminant — because that is what the value holds.
                let got = self.temp(Ty::Int(IntTy::I32));
                self.assign(got, Rvalue::Discriminant(place.clone()));
                self.assign(
                    yes,
                    Rvalue::Binary(BinOp::Eq, Operand::Copy(got), Operand::Int(*tag, Ty::Int(IntTy::I32))),
                );
            }
            TPat::OptionSome { .. } | TPat::OptionTuple { .. } | TPat::OptionNested { .. } => {
                self.assign(yes, Rvalue::OptionTag { value: place.clone(), negated: false });
            }
            TPat::OptionNone => {
                self.assign(yes, Rvalue::OptionTag { value: place.clone(), negated: true });
            }
            TPat::Int { value, .. } => {
                let (operand, ty) = self.pattern_value(place);
                self.assign(yes, Rvalue::Binary(BinOp::Eq, operand, Operand::Int(*value, ty)));
            }
            TPat::Bool(value) => {
                let (operand, _) = self.pattern_value(place);
                self.assign(yes, Rvalue::Binary(BinOp::Eq, operand, Operand::Bool(*value)));
            }
            // A `&str` pattern is the byte comparison `==` makes between two of
            // them: the literal is a constant pair in the body's own table, and the
            // intrinsic walks both runs.
            TPat::Str(text) => {
                let (operand, _) = self.pattern_value(place);
                let index = self.mir.literals.len() as u32;
                self.mir.literals.push(Literal::data(text.as_bytes().to_vec()));
                self.assign(
                    yes,
                    Rvalue::Call {
                        callee: Callee::Intrinsic(Intrinsic::StrEq),
                        args: vec![operand, Operand::Str(index)],
                    },
                );
            }
            // Both ends of a range are one comparison each, and the test is their
            // conjunction. The bound is the scrutinee's own type, so a `char`
            // range compares code points and an integer one its values.
            TPat::IntRange { lo, hi, inclusive, .. } => {
                let (operand, ty) = self.pattern_value(place);
                let above = self.temp(Ty::Bool);
                self.assign(above, Rvalue::Binary(BinOp::Ge, operand, Operand::Int(*lo, ty)));
                let below = self.temp(Ty::Bool);
                let op = match inclusive {
                    true => BinOp::Le,
                    false => BinOp::Lt,
                };
                self.assign(below, Rvalue::Binary(op, operand, Operand::Int(*hi, ty)));
                self.assign(yes, Rvalue::Binary(BinOp::BitAnd, Operand::Copy(above), Operand::Copy(below)));
            }
            // The length is the whole test: `[a, b]` matches a slice of two and
            // `[a, b, ..]` a slice of at least two, and against an array the type
            // already decided it, so there is no test to make.
            TPat::Slice { test, .. } => {
                let (compare, len) = match test {
                    SliceTest::Always => return None,
                    SliceTest::Exact(len) => (BinOp::Eq, *len),
                    SliceTest::AtLeast(len) => (BinOp::Ge, *len),
                };
                let got = self.temp(Ty::Int(IntTy::Usize));
                self.assign(got, Rvalue::Len(place.clone()));
                self.assign(
                    yes,
                    Rvalue::Binary(compare, Operand::Copy(got), Operand::Int(len as i128, Ty::Int(IntTy::Usize))),
                );
            }
            TPat::Or(alternatives) => {
                // Each alternative tests the same place, and one of them
                // covering everything makes the whole pattern cover it.
                let mut combined: Option<Operand> = None;
                for alternative in alternatives {
                    let Some(cond) = self.pattern_test(alternative, place) else { return None };
                    combined = Some(match combined {
                        None => cond,
                        Some(previous) => {
                            let either = self.temp(Ty::Bool);
                            self.assign(either, Rvalue::Binary(BinOp::BitOr, previous, cond));
                            Operand::Copy(either)
                        }
                    });
                }
                let Some(combined) = combined else { return None };
                self.assign(yes, Rvalue::Use(combined));
            }
            // `x @ P` binds nothing that changes whether the value matches: the
            // test is `P`'s, made against the same place — a bare binding would
            // have no test at all.
            TPat::At { inner, .. } => return self.pattern_test(inner, place),
        }
        Some(Operand::Copy(yes))
    }

    /// The operand a pattern's scalar test compares, and the type that value has.
    /// A pattern over a reference is matched against the value the reference names
    /// — the checker peels the same layers to type it — so the place the pattern
    /// hands the test carries those dereferences, and the comparison reads through
    /// them into a temporary rather than testing the address the scrutinee local
    /// holds. The layer types come from the checker's own
    /// `pattern_pointee_once`, so the two cannot disagree about what is behind a
    /// reference.
    fn pattern_value(&mut self, place: &Place) -> (Operand, Ty) {
        let mut ty = self.mir.locals.get(place.local.0 as usize).copied().unwrap_or(Ty::Unit);
        if place.projections.is_empty() {
            return (Operand::Copy(place.local), ty);
        }
        for projection in &place.projections {
            match projection {
                Projection::Deref => ty = busty_store::reference_layer(ty, &self.store.pointees).map_or(ty, |layer| layer.ty),
                // A scalar test is made against the pattern's own place, whose only
                // projections are the dereferences above; a field has its own local.
                _ => {}
            }
        }
        let value = self.temp(ty);
        self.assign(value, Rvalue::Read(place.clone()));
        (Operand::Copy(value), ty)
    }

    /// Whether this pattern takes a `Copy`-less value out of the scrutinised
    /// place by value, which is the move rustc makes and the only one it makes.
    /// `Some(x)` binding a `u64` copies the payload and leaves the field where it
    /// is; the same pattern binding a `String` moves it, so the place it came from
    /// is emptied and its own owner no longer frees what the binding now holds. A
    /// binding written `ref` holds the payload's address and takes nothing.
    ///
    /// This is the question the type checker answers in its own `pattern_moves`,
    /// from the same `Copy` rows, so a field this lowering empties is a field that
    /// checker refuses to read afterwards — and a field it leaves alone is one the
    /// program is free to read again, which is what makes leaving it alone the
    /// right answer rather than conservative bookkeeping.
    fn pattern_takes_payload(&self, pattern: &TPat) -> bool {
        let takes = |local: &u32| {
            let ty = self.mir.locals.get(*local as usize).copied().unwrap_or(Ty::Unit);
            !self.res.is_copy(self.store, ty)
        };
        match pattern {
            TPat::Bind(local) => takes(local),
            TPat::OptionSome { local, by_ref, binds } => *binds && !*by_ref && takes(local),
            TPat::OptionTuple { payload, elements, payload_by_ref, binds } => {
                *binds
                    && ((!*payload_by_ref && takes(payload))
                        || elements.iter().any(|(local, by_ref)| !*by_ref && takes(local)))
            }
            // The payload is moved into its own local whatever the nested pattern
            // then binds out of it, so the payload's own type is the question.
            TPat::OptionNested { payload, by_ref, .. } => !*by_ref && takes(payload),
            TPat::Variant { bindings, nested, .. } => {
                bindings.iter().any(|(_, local, by_ref)| !*by_ref && takes(local))
                    || nested.iter().any(|field| self.pattern_takes_payload(&field.inner))
            }
            // A written `&P` reads the pointee into a local through the borrow and
            // matches the inner pattern against that: nothing is taken out of the
            // scrutinised place, and the checker refuses a non-`Copy` pointee by
            // name (`E0507`), so every binding under this arm is a copy.
            TPat::RefDeref { .. } => false,
            TPat::Slice { bindings, .. } => bindings.iter().any(|(_, _, local)| takes(local)),
            // The name holds the whole value; the checker refuses a sub-pattern
            // that takes an owning part out of it, so the binding is the question.
            TPat::At { local, inner } => takes(local) || self.pattern_takes_payload(inner),
            TPat::Or(alternatives) => alternatives.iter().any(|alternative| self.pattern_takes_payload(alternative)),
            TPat::Wild | TPat::Bool(_) | TPat::Str(_) | TPat::Int { .. } | TPat::IntRange { .. } | TPat::OptionNone => false,
        }
    }

    /// The type a test of one variant field compares: the field's own type, which
    /// is what the place names — never the borrow `field.local` holds. A field type
    /// the checker left as an inference variable is settled in the body's own
    /// locals (a scalar matched by value names the same type in both), so the
    /// local's answer is the one that can be emitted; an open type in a temp is this
    /// compiler's own bug and codegen refuses it by name.
    fn pattern_test_ty(&self, field: &busty_typeck::VariantField) -> Ty {
        match matches!(field.ty, Ty::IntVar(_) | Ty::FloatVar(_) | Ty::GenVar(_) | Ty::Param(_) | Ty::Assoc(_)) {
            false => field.ty,
            true => match self.mir.locals.get(field.local as usize).copied() {
                Some(local) if !local.is_reference() => local,
                _ => field.ty,
            },
        }
    }

    /// Empty the slot a pattern binding took a buffer out of, so the value the
    /// binding was copied from releases nothing: a `String` or a `Vec` is three
    /// words, and zeroing them is what `MoveVec` does for a binding.
    ///
    /// The place is walked to its buffer-owning leaves rather than tested at the
    /// top. A field that is a tuple with an owning element — `let ((a, b), c) = t`
    /// over `((String, String), u8)` — owns those buffers one level down, and
    /// emptying only a place whose *own* type is a buffer left the source still
    /// owning them: both released the same allocation, so the program printed its
    /// line and then died with `free(): double free detected in tcache 2`, and over
    /// a temporary the reads came out of the freed memory.
    ///
    /// A place reached through a reference is left alone: it is the borrowed
    /// value's own storage, and the binding did not take anything out of it.
    fn empty_moved_place(&mut self, place: &Place, ty: Ty) {
        if !matches!(place.projections.last(), None | Some(Projection::Field(_))) {
            return;
        }
        self.empty_buffers_at(place, ty);
    }

    /// Every buffer the value at `place` owns, emptied where it sits.
    fn empty_buffers_at(&mut self, place: &Place, ty: Ty) {
        // An application is a template until monomorphisation settles it, and it
        // names its layout through its template, exactly as `payload_slot` reads it.
        let ty = match ty {
            Ty::App(app) => match self.res.decompose(Ty::App(app)) {
                Some((template, _)) => Ty::Adt(template),
                None => ty,
            },
            other => other,
        };
        match ty {
            Ty::String | Ty::Vec { .. } => {
                let empty = self.temp(ty);
                self.assign(empty, Rvalue::VecNew { elem: busty_store::ElemTy::Int(IntTy::U8) });
                self.emit(Statement::Store { place: place.clone(), value: Operand::Copy(empty) });
            }
            // A boxed str moved out of an option, tuple or struct payload leaves
            // the source's address word behind; zeroing it makes the source's drop
            // a null-pointer release that frees nothing.
            Ty::BoxStr => {
                self.emit(Statement::Inert(place.clone()));
            }
            Ty::Tuple(index) => {
                let Some(elements) = self.store.tuple_of(index).map(<[Ty]>::to_vec) else { return };
                for (slot, element) in elements.into_iter().enumerate() {
                    self.empty_buffers_at(&projected(place, Projection::Field(slot as u32)), element);
                }
            }
            // A struct's payload slots are its fields. An enum's are every
            // variant's: which one is live is the tag's business at runtime, every
            // write here lands on storage the moved-out value no longer reads, and
            // emptying all of them is what makes the source's drop free nothing —
            // whichever variant its tag names.
            Ty::Adt(def) => {
                let Some(layout) = self.res.layout(def) else { return };
                if layout.union {
                    return;
                }
                let variants: Vec<(u32, Vec<Ty>)> =
                    layout.variants.iter().map(|variant| (variant.first, variant.fields.clone())).collect();
                for (first, fields) in variants {
                    for (slot, field) in fields.into_iter().enumerate() {
                        self.empty_buffers_at(&projected(place, Projection::Field(first + slot as u32)), field);
                    }
                }
            }
            // `Some(x)`'s payload is one slot past the tag. A `None`'s payload is
            // uninitialised storage that nothing drops, so emptying it is a write
            // the value never reads.
            Ty::Option { elem } => {
                let payload = elem.ty(self.store);
                self.empty_buffers_at(&projected(place, Projection::Field(1)), payload);
            }
            // An array is one slot and no projection indexes it, so the whole array
            // is overwritten with an empty one: `[empty; N]` holds no buffer, and
            // any number of drops of it release nothing.
            Ty::Array { elem, len } => {
                let element = elem.ty(self.store);
                let Some(empty) = self.empty_owning_value(element) else { return };
                let array = self.temp(ty);
                self.assign(array, Rvalue::ArrayRepeat { value: empty, len });
                self.emit(Statement::Store { place: place.clone(), value: Operand::Copy(array) });
            }
            _ => {}
        }
    }

    /// A value of this type that owns no buffer, for the one place the walk above
    /// cannot enter: an array, whose elements have no projection of their own. It
    /// is `None` for a type this build cannot build empty — a box, a trait object,
    /// a raw pointer — which leaves an array of those to the drop that holds it.
    fn empty_owning_value(&mut self, ty: Ty) -> Option<Operand> {
        match ty {
            Ty::Unit => Some(Operand::Unit),
            Ty::Bool => Some(Operand::Bool(false)),
            Ty::Char | Ty::Int(_) => Some(Operand::Int(0, ty)),
            Ty::Float(_) => Some(Operand::Float(0.0, ty)),
            Ty::String | Ty::Vec { .. } => {
                let empty = self.temp(ty);
                self.assign(empty, Rvalue::VecNew { elem: busty_store::ElemTy::Int(IntTy::U8) });
                Some(Operand::Copy(empty))
            }
            Ty::Tuple(index) => {
                let elements = self.store.tuple_of(index)?.to_vec();
                let mut fields = Vec::with_capacity(elements.len());
                for element in elements {
                    fields.push(self.empty_owning_value(element)?);
                }
                let value = self.temp(ty);
                self.assign(value, Rvalue::Aggregate { variant: None, fields });
                Some(Operand::Copy(value))
            }
            Ty::Adt(def) => {
                let layout = self.res.layout(def)?;
                if layout.has_tag || layout.union {
                    return None;
                }
                let fields = layout.variants.first()?.fields.clone();
                let mut operands = Vec::with_capacity(fields.len());
                for field in fields {
                    operands.push(self.empty_owning_value(field)?);
                }
                let value = self.temp(ty);
                self.assign(value, Rvalue::Aggregate { variant: None, fields: operands });
                Some(Operand::Copy(value))
            }
            Ty::Array { elem, len } => {
                let empty = self.empty_owning_value(elem.ty(self.store))?;
                let value = self.temp(ty);
                self.assign(value, Rvalue::ArrayRepeat { value: empty, len });
                Some(Operand::Copy(value))
            }
            _ => None,
        }
    }

    /// A pattern's bindings, read out of the value at `place`: the locals it
    /// bound, for the scope to drop. An or-pattern is not here: `lower_pattern`
    /// branches over its alternatives so that only the one that matched binds.
    fn bind_pattern(&mut self, pattern: &TPat, place: &Place) -> Result<(), ()> {
        let through = place.projections.clone();
        let scrutinee_local = place.local;
        let bind = |builder: &mut Self, local: Local, value: Rvalue| {
            builder.assign(local, value);
            let ty = builder.mir.locals.get(local.0 as usize).copied().unwrap_or(Ty::Unit);
            if releases_on_drop(builder.store, ty) {
                builder.set_flag(local, true);
            }
        };
        match pattern {
            TPat::Bind(local) => {
                let same_as_scrutinee = self.mir.locals.get(*local as usize).copied()
                    == self.mir.locals.get(scrutinee_local.0 as usize).copied();
                let value = match through.is_empty() || same_as_scrutinee {
                    true => Rvalue::Use(Operand::Copy(scrutinee_local)),
                    false => Rvalue::Read(place.clone()),
                };
                bind(self, Local(*local), value);
                let ty = self.mir.locals.get(*local as usize).copied().unwrap_or(Ty::Unit);
                self.empty_moved_place(place, ty);
            }
            // `lower_pattern` binds the name itself, after `P`'s own bindings and
            // for the reason it gives there, so no `@` reaches this walk.
            TPat::At { .. } => {
                unreachable!("lower_pattern binds an `@` name itself, after the sub-pattern")
            }
            TPat::Variant { bindings, .. } => {
                for (index, local, by_ref) in bindings {
                    let mut projections = through.clone();
                    projections.push(Projection::Field(*index));
                    let place = Place { local: scrutinee_local, projections };
                    // A payload bound through a reference holds the field's
                    // address, not a copy of the field: copying a `String` or
                    // a struct out of a borrowed scrutinee would be two owners of
                    // one value. The checker marked that binding when it gave
                    // the local a reference type.
                    let value = match by_ref {
                        true => Rvalue::Borrow(place.clone()),
                        false => Rvalue::Read(place.clone()),
                    };
                    let ty = self.mir.locals.get(*local as usize).copied().unwrap_or(Ty::Unit);
                    bind(self, Local(*local), value);
                    // A payload taken by value out of the scrutinee is a *move* in
                    // rustc: the variant no longer holds it, so the value's own
                    // release does not free the buffer the binding now owns. The
                    // copy this build makes moves the three words, and the slot it
                    // came from is emptied with them.
                    if !*by_ref {
                        self.empty_moved_place(&place, ty);
                    }
                }
            }
            TPat::OptionSome { local, by_ref, binds } => {
                if !*binds {
                    return Ok(());
                }
                // `Some(_)`: nothing is bound, so nothing is read out of the
                // payload — a copy of its words in a local the arm then drops
                // would free the buffer the option still owns.
                // A binding by reference holds the payload's address rather than a
                // copy of its words: the option behind the reference keeps the
                // owner, and copying the header here would free one buffer twice.
                let value = match by_ref {
                    true => Rvalue::Borrow(option_payload_place(place)),
                    false => Rvalue::OptionPayload(place.clone()),
                };
                bind(self, Local(*local), value);
            }
            TPat::OptionTuple { payload, elements, payload_by_ref, binds } => {
                // `Some((_, _))`: every element is a wildcard, so the pattern is
                // a tag test and nothing more. There is no element to read the
                // payload for, and binding one anyway would free the tuple the
                // option still owns.
                if !*binds {
                    return Ok(());
                }
                // The payload local holds the tuple read out of the option — the
                // tuple's address when the option was read through a reference —
                // and each element local reads or borrows its field out of it.
                let value = match payload_by_ref {
                    true => Rvalue::Borrow(option_payload_place(place)),
                    false => Rvalue::OptionPayload(place.clone()),
                };
                bind(self, Local(*payload), value);
                let through = match payload_by_ref {
                    true => vec![Projection::Deref],
                    false => Vec::new(),
                };
                for (index, (local, by_ref)) in elements.iter().enumerate() {
                    let mut projections = through.clone();
                    projections.push(Projection::Field(index as u32));
                    let place = Place { local: Local(*payload), projections };
                    let value = match by_ref {
                        true => Rvalue::Borrow(place.clone()),
                        false => Rvalue::Read(place.clone()),
                    };
                    let ty = self.mir.locals.get(*local as usize).copied().unwrap_or(Ty::Unit);
                    bind(self, Local(*local), value);
                    // An element taken by value is the only owner of what it holds,
                    // so the slot it was read out of gives it up — the tuple element
                    // rule, one level in. An element left to a wildcard keeps its
                    // slot, and the payload local's drop releases it.
                    if !*by_ref {
                        self.empty_moved_place(&place, ty);
                    }
                }
                // The payload local holds a copy of the option's own payload, so the
                // option must give all of it up: `Some((a, b))` over
                // `Option<(String, String)>` printed its line and then freed both
                // buffers twice. A payload read through a reference owns nothing and
                // is left alone.
                if !*payload_by_ref {
                    let payload_ty = self.mir.locals.get(*payload as usize).copied().unwrap_or(Ty::Unit);
                    self.empty_buffers_at(&option_payload_place(place), payload_ty);
                }
            }
            TPat::Slice { bindings, rest, .. } => {
                // The length test has already passed, so each index is in bounds
                // and the read is the element the pattern named. An element written
                // after the `..` is counted from the end, so its index is the length
                // less however many follow it.
                for (index, from_end, local) in bindings {
                    let place = Place { local: scrutinee_local, projections: through.clone() };
                    let index = match from_end {
                        None => Operand::Int(*index as i128, Ty::Int(IntTy::Usize)),
                        Some(k) => {
                            let len = self.temp(Ty::Int(IntTy::Usize));
                            self.assign(len, Rvalue::Len(place.clone()));
                            let at = self.temp(Ty::Int(IntTy::Usize));
                            self.assign(
                                at,
                                Rvalue::Binary(
                                    BinOp::Sub,
                                    Operand::Copy(len),
                                    Operand::Int(*k as i128, Ty::Int(IntTy::Usize)),
                                ),
                            );
                            Operand::Copy(at)
                        }
                    };
                    let value = Rvalue::Index { base: place, index };
                    bind(self, Local(*local), value);
                }
                // `rest @ ..`: the run the `..` stands for is the subslice from its
                // start to the elements counted from the end — the same `SliceRange`
                // a written `&v[a..b]` is, whose end is the length when nothing
                // follows the `..`.
                if let Some((start, trailing, local)) = rest {
                    let base = Place { local: scrutinee_local, projections: through.clone() };
                    let len = self.temp(Ty::Int(IntTy::Usize));
                    self.assign(len, Rvalue::Len(base.clone()));
                    let end = match trailing {
                        0 => Operand::Copy(len),
                        _ => {
                            let sub = self.temp(Ty::Int(IntTy::Usize));
                            self.assign(
                                sub,
                                Rvalue::Binary(
                                    BinOp::Sub,
                                    Operand::Copy(len),
                                    Operand::Int(*trailing as i128, Ty::Int(IntTy::Usize)),
                                ),
                            );
                            Operand::Copy(sub)
                        }
                    };
                    let value = Rvalue::SliceRange {
                        base,
                        start: Operand::Int(*start as i128, Ty::Int(IntTy::Usize)),
                        end,
                        inclusive: false,
                    };
                    bind(self, Local(*local), value);
                }
            }
            TPat::Wild | TPat::OptionNone | TPat::Int { .. } | TPat::IntRange { .. } | TPat::Bool(_) | TPat::Str(_) => {}
            // The reference's pointee is read by `lower_pattern`, which then
            // matches the inner pattern against the local holding it.
            TPat::RefDeref { .. } => {}
            // `lower_pattern` sends each alternative here on its own path, so no
            // or-pattern and no `Some(or)` payload reaches this walk.
            TPat::Or(_) | TPat::OptionNested { .. } => {
                unreachable!("lower_pattern branches over an or-pattern's alternatives")
            }
        }
        Ok(())
    }

    /// A block's value as an operand: its tail's, or the unit value.
    fn block_value(&self, tail: Option<Operand>) -> Operand {
        match tail {
            Some(value) => value,
            None => Operand::Unit,
        }
    }
}

/// NLL-style liveness and borrow checking over one body. A check this compiler
/// does not implement is reported with a code; it never passes silently, because
/// a borrow check that misses a conflict compiles a crate rustc rejects.
///
/// The bodies this build produces hold no places, no borrows and no references —
/// every operand is a whole local or a constant, and `&`/`*`/field/index
/// projections are refused by the type checker before a body exists — so there is
/// nothing for a borrow check to reject. What makes that a checked claim rather
/// than an assumption is the structural audit below: every branch target exists,
/// every operand's local is declared, and no block falls off the end.
pub fn borrow_check(mir: &mut MirBody, diags: &mut Diags) -> bool {
    let locals = mir.locals.len() as u32;
    let blocks = mir.blocks.len() as u32;
    let mut ok = true;
    for (index, block) in mir.blocks.iter().enumerate() {
        let mut targets: Vec<Bb> = Vec::new();
        match block.terminator {
            Some(Terminator::Return(_)) | Some(Terminator::Unreachable) => {}
            Some(Terminator::Goto(target)) => targets.push(target),
            Some(Terminator::Switch { then_bb, else_bb, .. }) => {
                targets.push(then_bb);
                targets.push(else_bb);
            }
            None => {
                diags.error(
                    busty_diag::Code::NOT_BUILT,
                    busty_span::Span::DUMMY,
                    format!("MIR block {index} of def {} has no terminator to check", mir.owner),
                );
                ok = false;
            }
        }
        for target in targets {
            if target >= blocks {
                diags.error(
                    busty_diag::Code::NOT_BUILT,
                    busty_span::Span::DUMMY,
                    format!("MIR block {index} of def {} branches to block {target}, which does not exist", mir.owner),
                );
                ok = false;
            }
        }
        for statement in &block.statements {
            // Every local a statement touches: the destination, the place a read
            // or a write goes through, and every operand.
            let mut read: Vec<Local> = Vec::new();
            match statement {
                Statement::Assign(dest, rvalue) => {
                    read.push(*dest);
                    match rvalue {
                        Rvalue::AssocConst { .. } | Rvalue::AssocFn { .. } => {}
                        Rvalue::Use(operand) | Rvalue::Unary(_, operand) => {
                            read.extend(operand_local(operand))
                        }
                        Rvalue::Binary(_, left, right) => {
                            read.extend(operand_local(left));
                            read.extend(operand_local(right));
                        }
                        Rvalue::Call { callee, args } => {
                            read.extend(args.iter().filter_map(operand_local));
                            match callee {
                                Callee::Ptr(operand) | Callee::Closure(operand) => read.extend(operand_local(operand)),
                                Callee::Println(_)
                                | Callee::Panic(_)
                                | Callee::PanicFrame
                                | Callee::PanicNote
                                | Callee::Func(_)
                                | Callee::Intrinsic(_)
                                | Callee::Vtable { .. }
                                | Callee::Bound { .. } => {}
                            }
                        }
                        Rvalue::SliceDataPtr(operand) => read.extend(operand_local(operand)),
                        Rvalue::VecOrd { left, right, .. } => {
                            read.push(left.local);
                            read.push(right.local);
                        }
                        Rvalue::ElementLen { base, index } => {
                            read.push(base.local);
                            read.extend(operand_local(index));
                        }
                        Rvalue::OptionSome(operand) => read.extend(operand_local(operand)),
                        Rvalue::OptionPayload(place) => read.push(place.local),
                        Rvalue::OptionNone { .. } => {}
                        Rvalue::OptionUnwrapOr { option, default } => {
                            read.extend(operand_local(option));
                            read.extend(operand_local(default));
                        }
                        Rvalue::Closure { env, .. } => read.extend(env),
                        Rvalue::Read(place) | Rvalue::Borrow(place) | Rvalue::Discriminant(place) | Rvalue::Len(place) => {
                            read.push(place.local)
                        }
                        Rvalue::Index { base, index } | Rvalue::ElementRef { base, index } => {
                            read.push(base.local);
                            read.extend(operand_local(index));
                        }
                        Rvalue::Deref(operand) => read.extend(operand_local(operand)),
                        Rvalue::Cast { value, .. } => read.extend(operand_local(value)),
                        Rvalue::ElementGet { base, index, .. } => {
                            read.push(base.local);
                            read.extend(operand_local(index));
                        }
                        Rvalue::UnwrapOr { value, default } => {
                            read.extend(operand_local(value));
                            read.extend(operand_local(default));
                        }
                        Rvalue::IntMethod { value, arg, arg2, .. } => {
                            read.extend(operand_local(value));
                            if let Some(arg) = arg {
                                read.extend(operand_local(arg));
                            }
                            if let Some(arg) = arg2 {
                                read.extend(operand_local(arg));
                            }
                        }
                        Rvalue::PtrOffset { value, count } => {
                            read.extend(operand_local(value));
                            read.extend(operand_local(count));
                        }
                        Rvalue::PtrCopy { src, dst, count, .. } => {
                            read.extend(operand_local(src));
                            read.extend(operand_local(dst));
                            read.extend(operand_local(count));
                        }
                        Rvalue::PtrWriteBytes { dst, value, count } => {
                            read.extend(operand_local(dst));
                            read.extend(operand_local(value));
                            read.extend(operand_local(count));
                        }
                        Rvalue::ElemEq { left, right, .. } => {
                            read.extend(operand_local(left));
                            read.extend(operand_local(right));
                        }
                        Rvalue::MakeSlice { place, .. } => read.push(place.local),
                        Rvalue::StrJoin { base, sep, .. } => {
                            read.push(base.local);
                            read.extend(operand_local(sep));
                        }
                        Rvalue::VecEq { left, right, .. } => {
                            read.push(left.local);
                            read.push(right.local);
                        }
                        Rvalue::SliceRange { base, start, end, .. } => {
                            read.push(base.local);
                            read.extend(operand_local(start));
                            read.extend(operand_local(end));
                        }
                        Rvalue::ArrayLiteral(elements) => read.extend(elements.iter().filter_map(operand_local)),
                        Rvalue::ArrayRepeat { value, .. } => read.extend(operand_local(value)),
                        Rvalue::Aggregate { fields, .. } => {
                            read.extend(fields.iter().filter_map(operand_local))
                        }
                        Rvalue::ClosureFnPtr(operand)
                        | Rvalue::Heap(operand)
                        | Rvalue::BoxSliceFrom(operand)
                        | Rvalue::BoxUnsize { value: operand, .. }
                        | Rvalue::VecFromSlice(operand)
                        | Rvalue::BorrowedElems(operand)
                        | Rvalue::MakeDyn { value: operand, .. } => read.extend(operand_local(operand)),
                        Rvalue::MakeStr(place) => read.push(place.local),
                        Rvalue::CStrBox(place) | Rvalue::StrBox(place) | Rvalue::VecBox(place) | Rvalue::StrIntoBytes(place) | Rvalue::CStrRef(place) | Rvalue::CStrBytes(place) => read.push(place.local),
                        Rvalue::StrCharStep { base, .. } => read.push(base.local),
                        Rvalue::StringNew => {}
                        Rvalue::StringWithCapacity(cap) => read.extend(operand_local(cap)),
                        Rvalue::StringFrom(operand) | Rvalue::StrPush { value: operand, .. } | Rvalue::CharPush { value: operand, .. } => {
                            read.extend(operand_local(operand));
                            if let Rvalue::StrPush { base, .. } | Rvalue::CharPush { base, .. } = rvalue {
                                read.push(base.local);
                            }
                        }
                        Rvalue::StrInsert { base, at, value } => {
                            read.push(base.local);
                            read.extend(operand_local(at));
                            read.extend(operand_local(value));
                        }
                        Rvalue::StrRemove { base, at } => {
                            read.push(base.local);
                            read.extend(operand_local(at));
                        }
                        Rvalue::StrTruncate { base, len } => {
                            read.push(base.local);
                            read.extend(operand_local(len));
                        }
                        Rvalue::StrReplaceRange { base, start, end, value, .. } => {
                            read.push(base.local);
                            read.extend(operand_local(start));
                            read.extend(operand_local(end));
                            read.extend(operand_local(value));
                        }
                        Rvalue::StringView(place) => read.push(place.local),
                        Rvalue::StrLit { .. } | Rvalue::BytesLit { .. } | Rvalue::ConstLit { .. } => {}
                        Rvalue::VecNew { .. } => {}
                        Rvalue::VecWithCapacity { cap, .. } => read.extend(operand_local(cap)),
                        Rvalue::Capacity(place) | Rvalue::Pop(place) | Rvalue::PopFront(place) => {
                            read.push(place.local)
                        }
                        Rvalue::Remove { base, index, .. } => {
                            read.push(base.local);
                            read.extend(operand_local(index));
                        }
                        Rvalue::OptionTag { value, .. } => read.push(value.local),
                        Rvalue::OptionAsRef(place) => read.push(place.local),
                        Rvalue::FloatMethod { value, .. } | Rvalue::FloatFromBits { value, .. } => {
                            read.extend(operand_local(value))
                        }
                        Rvalue::StrReplace { base, from, to } => {
                            read.extend(operand_local(base));
                            read.extend(operand_local(from));
                            read.extend(operand_local(to));
                        }
                        Rvalue::StrAsciiCase { base, .. } => read.extend(operand_local(base)),
                        Rvalue::StrRepeat { base, count } => {
                            read.extend(operand_local(base));
                            read.extend(operand_local(count));
                        }
                        Rvalue::StrFind { base, pat, .. } => {
                            read.extend(operand_local(base));
                            read.extend(operand_local(pat));
                        }
                        Rvalue::StrToString(operand) | Rvalue::CowView(operand) | Rvalue::StrTrim { base: operand, .. } | Rvalue::CowIntoOwned(operand) => read.extend(operand_local(operand)),
                        Rvalue::StrTest { base, pat, .. } => { read.extend(operand_local(base)); read.extend(operand_local(pat)); }
                        Rvalue::StrTestBy { base, pred, .. } => { read.extend(operand_local(base)); read.extend(operand_local(pred)); }
                        Rvalue::BTreeNew { .. } => {}
                        Rvalue::BTreeInsert { map, key, value } => {
                            read.push(map.local);
                            read.extend(operand_local(key));
                            read.extend(operand_local(value));
                        }
                        Rvalue::BTreeGet { map, key, .. } | Rvalue::BTreeContains { map, key, .. } | Rvalue::BTreeRemove { map, key, .. } => {
                            read.push(map.local);
                            read.extend(operand_local(key));
                        }
                        Rvalue::BTreeLen(place) => read.push(place.local),
                        Rvalue::BTreeWalkNew { map } => read.push(map.local),
                        Rvalue::BTreeEntryNew { map, key } => {
                            read.push(map.local);
                            read.extend(operand_local(key));
                        }
                        Rvalue::BTreeOrInsert { entry, value } => {
                            read.extend(operand_local(entry));
                            read.extend(operand_local(value));
                        }
                        Rvalue::BTreeEntryPresent { entry } | Rvalue::BTreeEntryIntoMut { entry } | Rvalue::BTreeEntryValue { entry, .. } => {
                            read.extend(operand_local(entry));
                        }
                        Rvalue::BTreeEntryInsert { entry, value } => {
                            read.extend(operand_local(entry));
                            read.extend(operand_local(value));
                        }
                        Rvalue::BTreeEntryRemove { entry } | Rvalue::BTreeEntryRemoveEntry { entry } => read.extend(operand_local(entry)),
                        Rvalue::BTreeNext { map, index } => {
                            read.extend(operand_local(map));
                            read.push(*index);
                        }
                        Rvalue::BTreeSetInsert { set, elem }
                        | Rvalue::BTreeSetContains { set, elem }
                        | Rvalue::BTreeSetRemove { set, elem } => {
                            read.push(set.local);
                            read.extend(operand_local(elem));
                        }
                        Rvalue::BTreeClear(place) => read.push(place.local),
                        Rvalue::BTreeAppend { map, other } => {
                            read.push(map.local);
                            read.push(other.local);
                        }
                        Rvalue::ListStep { cursor } => read.push(*cursor),
                        Rvalue::ListPop { list, .. } | Rvalue::ListClear { list, .. } => read.push(list.local),
                        Rvalue::CatchUnwind { callee, value } => {
                            read.extend(operand_local(callee));
                            read.push(*value);
                        }
                    }
                }
                Statement::Store { place, value } => {
                    read.push(place.local);
                    read.extend(operand_local(value));
                }
                Statement::Drop(place) | Statement::FreeBox(place) | Statement::Inert(place) => read.push(place.local),
                Statement::StoreIndex { base, index, value } => {
                    read.push(base.local);
                    read.extend(operand_local(index));
                    read.extend(operand_local(value));
                }
                Statement::Push { base, value } => {
                    read.push(base.local);
                    read.extend(operand_local(value));
                }
                Statement::Clear { base, from } | Statement::DropVec { base, from } | Statement::DropArray { base, from } => {
                    read.push(base.local);
                    read.push(*from);
                }
                Statement::ReleaseVec { base } => read.push(base.local),
                Statement::MoveVec { from, to } => {
                    read.push(from.local);
                    read.push(*to);
                }
                Statement::VecExtend { base, other } => {
                    read.push(base.local);
                    read.push(other.local);
                }
                Statement::VecSort { base, .. } => read.push(base.local),
                Statement::Reserve { base, additional } => {
                    read.push(base.local);
                    read.extend(operand_local(additional));
                }
                Statement::Swap { base, i, j } => {
                    read.push(base.local);
                    read.extend(operand_local(i));
                    read.extend(operand_local(j));
                }
                Statement::Insert { base, index, value, .. } => {
                    read.push(base.local);
                    read.extend(operand_local(index));
                    read.extend(operand_local(value));
                }
                Statement::Truncate { base, len, from, .. } => {
                    read.push(base.local);
                    read.push(*from);
                    read.extend(operand_local(len));
                }
                Statement::Dedup { base, .. } => read.push(base.local),
                Statement::ElementMove { base, from, to, .. } => {
                    read.push(base.local);
                    read.extend(operand_local(from));
                    read.extend(operand_local(to));
                }
                Statement::ElementDrop { base, index, .. } => {
                    read.push(base.local);
                    read.extend(operand_local(index));
                }
                Statement::SetVecLen { base, value } => {
                    read.push(base.local);
                    read.extend(operand_local(value));
                }
                Statement::VecDrain { base, .. } => read.push(base.local),
            }
            for local in read {
                if local.0 >= locals {
                    diags.error(
                        busty_diag::Code::NOT_BUILT,
                        busty_span::Span::DUMMY,
                        format!(
                            "MIR for def {} reads local {} of {locals}: a local was never declared",
                            mir.owner, local.0
                        ),
                    );
                    ok = false;
                }
            }
        }
    }
    ok
}

fn operand_local(operand: &Operand) -> Option<Local> {
    match operand {
        Operand::Copy(local) => Some(*local),
        Operand::Int(..) | Operand::Float(..) | Operand::Bool(_) | Operand::Unit | Operand::FnAddr(_) | Operand::Str(_) => None,
    }
}

#[derive(Default)]
pub struct BorrowState {
    pub loans: Vec<(u32, u32)>,
}

impl Footprint for BorrowState {
    fn resident_bytes(&self) -> u64 {
        busty_span::vec_capacity_bytes(&self.loans)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use busty_diag::Code;
    use busty_span::Span;
    use busty_typeck::LocalDecl;

    /// A crate with nothing in it: these bodies are lowered without one, and the
    /// resolution they are lowered against names no items.
    fn empty_crate() -> (Store, Resolution) {
        let mut store = Store::new();
        let mut diags = Diags::new();
        let file = busty_syntax::ParsedFile { file: busty_span::FileId(0), items: Vec::new(), attrs: Vec::new() };
        let res = busty_resolve::register(&mut store, file, Default::default(), &Default::default(), &[], &[], false, &mut diags);
        assert!(!diags.has_errors(), "an empty crate resolves without diagnostics: {:?}", diags.items());
        (store, res)
    }

    fn local(name: &str, ty: Ty) -> LocalDecl {
        LocalDecl {
            name: name.to_owned(),
            ty,
            mutable: false,
            param: false,
            span: Span::DUMMY,
            scope: 0,
            moved: false,
            moved_paths: Vec::new(),
            init: true,
            assigned: true,
            untyped: false,
        }
    }

    /// `fn f() -> () { text.constant(); }`: a method whose `self` is a two-word
    /// view the lowerer has no receiver convention for. Which view that is changes
    /// as conventions are added (`str` gained one, and the fixture below walks
    /// candidates rather than naming one), and what the test asserts is the
    /// property that must hold for *whichever* shape the lowerer cannot lower.
    fn body_with_an_unsupported_statement(receiver_ty: Ty) -> CheckedBody {
        let receiver = TExpr { ty: receiver_ty, span: Span::DUMMY, kind: TExprKind::Local(0) };
        let call = TExpr {
            ty: Ty::Int(IntTy::U64),
            span: Span::DUMMY,
            kind: TExprKind::MethodCall {
                callee: 1,
                inst: Vec::new(),
                receiver: Box::new(receiver),
                autoref: Some(false),
                args: Vec::new(),
            },
        };
        body_with(Some(TStmt::Expr(call)), receiver_ty)
    }

    fn body_with(stmt: Option<TStmt>, receiver_ty: Ty) -> CheckedBody {
        CheckedBody {
            owner: 0,
            body: 0,
            ty: Ty::Unit,
            sig: busty_store::FnSig { unsafety: false, params: Vec::new(), ret: Ty::Unit },
            locals: vec![local("text", receiver_ty), local("t0", Ty::Int(IntTy::U64))],
            params: Vec::new(),
            block: TBlock { stmts: stmt.into_iter().collect(), tail: None, ty: Ty::Unit, diverges: false },
            closure: None,
            statics: Vec::new(),
            generic: Vec::new(),
            closures: Vec::new(),
            opaque_needed: false,
            report: None,
        }
    }

    /// A statement the lowerer cannot lower is a refusal naming the item, never a
    /// body that stops part way: the statements after it would never run, and a
    /// binary built from the part that lowered prints less and exits 0.
    ///
    /// The candidates are the two-word views a receiver can have; the test takes
    /// the first the lowerer still refuses. When every one of them lowers there is
    /// no shape left that exercises this path, and the test says so instead of
    /// passing on nothing.
    #[test]
    fn a_body_that_cannot_be_lowered_is_refused_by_name() {
        let (store, res) = empty_crate();
        let candidates = [
            Ty::Str,
            Ty::Slice { elem: ElemTy::Int(IntTy::U8), mutable: false, raw: false },
            Ty::String,
            Ty::Vec { elem: ElemTy::Int(IntTy::U8) },
        ];
        let mut refusals = 0;
        for receiver_ty in candidates {
            let checked = body_with_an_unsupported_statement(receiver_ty);
            let mut diags = Diags::new();
            let built = build(&store, &res, &checked, checked.body, &mut diags);
            if built.is_some() {
                // A receiver the lowerer now handles: the body's MIR exists, and
                // the guard had nothing to report.
                assert_eq!(diags.errors(), 0, "built {:?} and still reported an error: {:?}", receiver_ty, diags.items());
                continue;
            }
            refusals += 1;
            let errors: Vec<&busty_diag::Diagnostic> =
                diags.items().iter().filter(|d| d.code == Some(Code::NOT_BUILT)).collect();
            assert_eq!(errors.len(), 1, "expected one BUSTY001 for {:?}, got {:?}", receiver_ty, diags.items());
            let message = &errors[0].message;
            assert!(message.contains("def 0"), "the refusal for {:?} does not name the item: {message}", receiver_ty);
            assert!(
                message.contains("shorter function"),
                "the refusal for {:?} does not say what it avoids: {message}",
                receiver_ty
            );
        }
        assert!(
            refusals > 0,
            "every candidate receiver lowers now, so this fixture exercises nothing: give it a shape the lowerer still refuses"
        );
    }

    /// A vector binding's release cursor starts at "nothing has left this vector"
    /// on *every* path through the body, not only on the path that reaches the
    /// release. The entry block writes that zero before anything else runs, so a
    /// panic earlier in the body walks a cursor that was never advanced rather
    /// than whatever the slot held — a garbage index frees the elements from the
    /// wrong place, and a second free of the buffer is the shape it takes.
    #[test]
    fn a_release_cursor_starts_at_zero_on_every_path() {
        let (store, res) = empty_crate();
        let elem = ElemTy::Int(IntTy::I64);
        let vec_ty = Ty::Vec { elem };
        let binding = TStmt::Let {
            local: 0,
            init: Some(TExpr { ty: vec_ty, span: Span::DUMMY, kind: TExprKind::VecNew { elem, capacity: None } }),
        };
        let mut checked = body_with(Some(binding), Ty::Unit);
        // The binding's declared type is what makes its release a vector's, and the
        // fixture's receiver is a unit: the local is rewritten rather than the
        // whole body.
        checked.locals[0] = local("v", vec_ty);
        let mut diags = Diags::new();
        let mir = build(&store, &res, &checked, checked.body, &mut diags).expect("a vector binding lowers");
        assert_eq!(diags.errors(), 0, "{:?}", diags.items());
        let cursors: Vec<Local> = mir.unwind.iter().filter_map(|entry| entry.from).collect();
        assert!(!cursors.is_empty(), "the vector binding has a release, so its cursor is in the plan: {:#?}", mir.unwind);
        for cursor in cursors {
            let first = mir.blocks.first().and_then(|block| block.statements.first());
            let zeroed = match first {
                Some(Statement::Assign(local, Rvalue::Use(Operand::Int(0, _)))) => *local == cursor,
                _ => false,
            };
            assert!(zeroed, "the entry block starts the cursor at zero, and here it starts with {first:?}");
        }
    }

    /// The same body without the statement lowers: the refusal above is the
    /// statement's, not an artefact of the fabricated body.
    #[test]
    fn a_body_that_lowers_is_built() {
        let (store, res) = empty_crate();
        let checked = body_with(None, Ty::Str);
        let mut diags = Diags::new();
        let built = build(&store, &res, &checked, checked.body, &mut diags);
        assert!(built.is_some(), "a body of one unit statement did not lower: {:?}", diags.items());
        assert_eq!(diags.errors(), 0);
    }
}
