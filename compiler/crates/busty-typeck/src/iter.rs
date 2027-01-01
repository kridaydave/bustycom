//! Iterator chains: `iter`/`into_iter`, the adapters over them, and the consumers
//! that end one.
//!
//! ## What an iterator is here
//!
//! There is no `Iterator` trait in this build and no associated type to give it an
//! `Item`: `trait Iterator { type Item; … }` is a construct resolve refuses by name.
//! What a chain *is*, then, is not a value holding a cursor — it is the sequence an
//! adapter names, lowered to the loops this build already has (a `for` over a slice
//! or a vector, a `while` over an index, an index read, a `Vec::push`) built from the
//! `TExpr` kinds the corpus already pins. MIR and codegen learned nothing for this
//! file, which is the point: a chain lowered to a new runtime shape would be a
//! second implementation of every one of those loops.
//!
//! The item of a chain is **the item rustc's is**. A borrowed sequence — `iter()` on
//! a `Vec`, an array, a slice or a `&Vec`, and `into_iter()` on any of them but a
//! vector — hands `&T`: `needle.iter().enumerate()` is `(usize, &u8)`, `last()` is
//! `Option<&u8>` and `collect::<Vec<&u8>>()` is a vector of addresses. A sequence
//! taken by value (`v.into_iter()`, `arr.into_iter()`) hands `T`, because the loop
//! owns the buffer it reads.
//!
//! The item is carried as a value or as an address by the same rule the `for` head
//! already used — a slice loop reads the element's **address** (`ElementRef`), not a
//! copy of it — so a chain materialised into a vector holds the addresses the
//! sequence holds, and one answer decides both paths. A value handed where rustc
//! hands a reference does not refuse: it compiles and binds a copy, so `*x` fails a
//! line later at E0614 pointing at the wrong statement and `Vec<&T>` collects the
//! values. `compiler/corpus/README.md` names the divergences that remain.
//!
//! ## The pieces
//!
//! A chain is a [`Source`], the [`Step`]s applied in the order written, and one
//! [`Ask`] — what the consumer wants from each item. The whole of it becomes one
//! [`TBlock`]: a loop with the steps inlined into its body (`map` a call whose
//! result the next step reads, `filter` a `continue`, `take` a `break`, `skip` a
//! `continue`) and the consumer's own statement at the end of that body. `rev` is
//! the one step that cannot be inlined into a forward loop, so it materialises what
//! came before it into a vector and reverses that.
//!
//! A chain written at one expression is checked from the syntax down, so its
//! closures run where `take` says rather than where they were written — the
//! laziness rustc has, for every chain without a `rev`: a `rev` materialises what
//! came before it, and the closures above one run for the whole sequence. A chain
//! bound to a name (`let it = v.iter();`) is materialised where it is bound, which
//! is the other boundary the README names.

use busty_diag::Code;
use busty_span::Span;
use busty_store::{DefId, ElemTy, FloatTy, FnSig, IntTy, Store, Ty};
use busty_syntax::{BinOp, ClosureExpr, ClosureParamTree, ExprKind, ExprTree, MethodCallExpr, PatTree, PathExpr, TySrc};

use crate::{refusal, Checker, LocalDecl, LocalId, Lookup, TBlock, TExpr, TExprKind, TPat, TPlace, TProjection, TStmt};

/// The calls that name a sequence: the sources.
const SOURCES: [&str; 2] = ["iter", "into_iter"];
/// The calls that transform a sequence into another one.
const ADAPTERS: [&str; 15] = [
    "map", "flat_map", "filter_map", "filter", "take", "skip", "skip_while", "rev", "enumerate", "zip", "cloned", "copied", "fuse",
    "flatten", "peekable",
];
/// The calls that end a sequence with a value.
const CONSUMERS: [&str; 23] = [
    "collect", "count", "sum", "for_each", "last", "next", "nth", "find", "find_map", "fold", "try_fold", "any", "all",
    "position", "rposition", "product", "peek", "max", "min", "min_by_key", "max_by_key", "partition", "unzip",
];

/// Whether an expression names the conversion trait method used as a value:
/// `Into::into` or `From::from`. In a generic body the item's implementing type is
/// a parameter with the trait as a bound, not a concrete `From` impl whose address
/// could name one function item; lowering it to a method call on the item keeps
/// the conversion dispatchable at instantiation.
fn is_conversion_method(expr: &ExprTree) -> bool {
    let ExprKind::Path(payload) = &expr.kind else { return false };
    let segments = &payload.segments;
    let tail = segments.len().saturating_sub(2);
    matches!(&segments[tail..], [trait_name, method] if (trait_name == "Into" && method == "into") || (trait_name == "From" && method == "from"))
}

/// The closure `|x| x.into()` a conversion trait method read as a value stands for.
fn conversion_closure(span: Span) -> ExprTree {
    let name = "converted";
    let param = ExprTree {
        span,
        kind: ExprKind::Path(Box::new(PathExpr { segments: vec![name.to_owned()], span, type_args: Vec::new(), qualifier_type_args: Vec::new() })),
    };
    ExprTree {
        span,
        kind: ExprKind::Closure(Box::new(ClosureExpr {
            params: vec![ClosureParamTree {
                pattern: PatTree::Binding { name: name.to_owned(), mutable: false, by_ref: None, span },
                ty: None,
                span,
            }],
            body: Box::new(ExprTree {
                span,
                kind: ExprKind::MethodCall(Box::new(MethodCallExpr {
                    receiver: Box::new(param),
                    name: "into".to_owned(),
                    name_span: span,
                    type_args: Vec::new(),
                    args: Vec::new(),
                })),
            }),
            by_move: false,
            ret: None,
        })),
    }
}

/// Where a chain's elements come from.
enum Source {
    /// A slice value — `&v`, `&arr`, a subslice, a `&[T]` parameter — read by index.
    /// `borrowed` says the sequence is a view of a buffer somebody else owns, so
    /// its item is the address of the slot rather than the value in it: every
    /// `iter()`, and an `into_iter()` on a slice. An array taken by value
    /// (`arr.into_iter()`) hands its elements as values, exactly as a vector's
    /// `into_iter()` does.
    ///
    /// `mutable` says the walk is over a `&mut [T]` rather than a `&[T]` —
    /// `v.iter_mut()`, whose item rustc makes `&mut T`. The address the loop hands
    /// is the element's own either way; the mood is part of the item's *type*, so
    /// it is what lets a write through the item reach the sequence (`*x = 7`) and
    /// what makes one through a shared walk rustc's E0594. `borrowed` and
    /// `mutable` are independent: `v.iter_mut()` is both, and an array taken by
    /// value is neither.
    Slice { value: TExpr, elem: ElemTy, borrowed: bool, mutable: bool },
    /// A vector taken by value: `v.into_iter()`. The loop owns the buffer and
    /// releases it at its end, exactly as `for x in v` already does.
    Vec { value: TExpr, elem: ElemTy },
    /// An array taken by value whose element owns a buffer: `arr.into_iter()`, and
    /// every chain rooted there. The walk owns one element per turn — the same
    /// `for` this build builds for `for x in arr` — because an array holds its
    /// elements in its own storage and a copy out of it would be a second owner of
    /// whatever the element points at.
    Array { value: TExpr, elem: ElemTy },
    /// A range written at the receiver (`(0..n).find(..)`): the counter a
    /// `for` over a range already walks, with no sequence behind it.
    Range { start: TExpr, end: TExpr, inclusive: bool, elem: ElemTy },
    /// A shipped iterator *value* as the head of a chain: a text iterator
    /// (`text.bytes().count()`, `text.chars().map(f).collect()`) or one of the
    /// two sequences named as types (`slice::Iter`, `alloc::vec::IntoIter`),
    /// bound to a name or handed in. Unlike the three above, the sequence is not
    /// a buffer this loop can index — the value carries its own cursor — so the
    /// loop asks the type's `next()` for each item, which is the shape
    /// `while let Some(x) = it.next() {}` already lowers to.
    ///
    /// `elem` is what that `next()` answers, not the element behind it:
    /// `slice::Iter<T>` hands `&T`, so a chain over one carries addresses exactly
    /// as a chain over `v.iter()` does.
    Cursor { value: TExpr, def: DefId, elem: ElemTy },
    /// A **projection** as the head of a chain: `streams.into_iter().map(f)` where
    /// `streams: I: IntoIterator` answers `<I as IntoIterator>::IntoIter`. The item
    /// is the one the *source's* declaration writes (`I: IntoIterator<Item = …>`),
    /// the adapters above it are the same ones a sequence's are, and the walk is a
    /// cursor — but the cursor's `next` is the trait's **declared** method, not an
    /// impl's, because nothing here has a concrete type to resolve one from.
    Projection { value: TExpr, elem: ElemTy, trait_def: DefId, slot: u32, method: Box<busty_resolve::TraitMethod> },
    /// `slice.windows(k)`: a borrowed slice yielded as overlapping `k`-length
    /// subslices. The loop walks the start index and rebuilds the subslice at it.
    Windows { base: TPlace, elem: ElemTy, slice: ElemTy, size: TExpr },
}

impl Source {
    fn elem(&self) -> ElemTy {
        match self {
            Source::Slice { elem, .. }
            | Source::Vec { elem, .. }
            | Source::Array { elem, .. }
            | Source::Range { elem, .. }
            | Source::Cursor { elem, .. }
            | Source::Projection { elem, .. } => *elem,
            Source::Windows { slice, .. } => *slice,
        }
    }
}

/// One adapter, with its argument checked against the item type the step before it
/// hands over.
enum Step {
    /// `by_ref` is the reference type the closure answered, when it answered one
    /// (`|p| &p.x`). The item this build carries is the pointee by value, which is
    /// the model every chain in this build follows; the answer is kept so a
    /// consumer that demands the reference's own type can be refused where rustc
    /// refuses it, instead of quietly receiving the value.
    Map { f: TExpr, to: ElemTy, by_ref: Option<Ty> },
    Filter { f: TExpr },
    /// `skip_while`: skip items while the predicate answers `true`, then keep the rest.
    SkipWhile { f: TExpr },
    /// `filter_map`: the closure answers an `Option`, and the item the step hands
    /// is its payload — a `None` is dropped and the sequence is shorter than its
    /// source. `to` is that payload's element, which is the element the rest of
    /// the chain reads.
    FilterMap { f: TExpr, to: ElemTy },
    Take(TExpr),
    Skip(TExpr),
    /// `enumerate`: the item becomes the pair `(usize, item)`, kept by the row the
    /// store interns for that tuple so every mention of the pair is one type.
    Enumerate { tuple: u32 },
    /// `zip`: the item becomes the pair `(left, right)`. The second sequence is
    /// collected into a vector where the adapter is written — this build's chain
    /// is a sequence, not a cursor — and the loop that walks the first reads that
    /// vector by an index of its own, stopping when it runs out.
    /// `second` is the type rustc names for the sequence on the right, when this
    /// file can spell it: a demand on the chain has to name rustc's `Zip<I, J>`,
    /// and the second iterator is part of that name.
    Zip { vec: TExpr, elem: ElemTy, tuple: u32, second: Option<String> },
    /// `cloned`/`copied`: rustc's `&T` item becomes the `T` behind it. `to` is the
    /// element the step hands on, and the loop reads it through the item's own
    /// address; `cloned` is which of the two names the step was written with, since
    /// rustc gives the two adapters a type each.
    Copied { to: ElemTy, cloned: bool },
    /// `flat_map`: each item is turned into a sequence by the closure and the
    /// chain walks that sequence's elements. The closure's answer is
    /// materialised where it is called — this build's chain is a sequence, not a
    /// cursor — and the vector those elements were gathered into is what the rest
    /// of the chain walks, exactly as `rev` walks its reversal.
    FlatMap { f: TExpr, inner: ElemTy },
    /// `flatten`: the item is itself a sequence, and the step hands that sequence's
    /// elements. `to` is the element the step hands on — `T` for an owned inner
    /// sequence (`vec::IntoIter<Vec<T>>`), `&T` for a borrowed one (`&Vec<T>`,
    /// which is `slice::Iter<Vec<T>>`'s item).
    Flatten { to: ElemTy },
    Rev,
    /// `fuse`: no instruction, and no item of its own. A chain here is a sequence
    /// walked once, so it already answers nothing after the end; the step exists to
    /// give the value the name rustc gives it — a `for`, `.next()` and a consumer
    /// walk it exactly like the iterator it was written on.
    Fuse,
}

/// A source and the steps written over it.
struct Chain {
    source: Source,
    /// The item the source hands the first step: the sequence's own element, or —
    /// for a borrowed sequence whose element owns a buffer — the address of the
    /// slot it holds (`ElemTy::Ref`), which is rustc's `&T`.
    item: ElemTy,
    steps: Vec<Step>,
    /// The statements the source needs before its loop: the binding of a temporary
    /// an array or vector value had to be read out of. They travel with the chain
    /// so the block that lowers it is the block that declares them.
    prelude: Vec<TStmt>,
    /// The binding an iterator value was read from, when the receiver named one.
    /// `next` advances it — the one consumer whose answer depends on what the last
    /// call left behind.
    bound: Option<TPlace>,
}

impl Chain {
    fn elem(&self) -> ElemTy {
        self.elems().last().copied().unwrap_or(self.item)
    }

    /// Whether the buffer the chain reads is a temporary this chain's own block
    /// declares. `vec![1, 2, 3].iter()` and `[1, 2, 3].iter()` are; a binding, a
    /// borrow of one and a `&[T]` parameter are not.
    ///
    /// A prelude local is not the answer by itself. The pointer a field read goes
    /// through is declared in this block too — `self.groups.iter().find(..)
    /// .expect(..).args.iter()`, clap's `command.rs:5059` — and the buffer the
    /// chain walks belongs to the pointee, not to that local. Only a place that
    /// reads the buffer itself declares storage that dies here.
    fn escapes(&self) -> bool {
        let value = match &self.source {
            Source::Slice { value, .. } => value,
            _ => return false,
        };
        match &value.kind {
            // A `Deref` in the place is a read through a pointer, so the storage
            // it names belongs to the pointee — `temp_place` leaves the field read
            // where it lies for exactly that reason — and not to this block.
            TExprKind::MakeSlice { place, .. } => {
                !place.projections.iter().any(|projection| matches!(projection, TProjection::Deref))
                    && self
                        .prelude
                        .iter()
                        .any(|stmt| matches!(stmt, TStmt::Let { local, .. } if *local == place.local))
            }
            // A borrow read out of a place or handed back by a call is somebody
            // else's buffer — `arg.as_bytes()`, a `&[T]` parameter — and outlives
            // the chain. Only a local this chain's own block declared dies with it.
            _ => false,
        }
    }

    /// Whether the item the consumer ends up with is an address out of the
    /// temporary's own storage, which is the only thing [`Self::escapes`] costs.
    ///
    /// The sequence's own element decides what a slot hands. A slot holding a
    /// *value* hands the address of that slot — `v.iter()`'s `&T`, and the `&x.key`
    /// a `map` projects out of one — so that address dies with the buffer. A slot
    /// holding an *address* hands the pointer it held, copied out of it: it names
    /// whatever buffer that pointer names, which is the element's own business — a
    /// `Vec<&Command>`'s slots hold pointers, and what they point at belongs to
    /// whoever owns those `Command`s.
    /// `nested` widens the item question to an address held inside a pair, which is
    /// what `iter().enumerate()`'s `(usize, &T)` is; see
    /// `item_could_name_the_sources_slots`.
    fn hands_the_sources_address(&self, store: &Store, nested: bool) -> bool {
        let item = self.elem();
        let carries = match nested {
            true => self.item_carries_an_address(store, item, 0),
            false => item.is_reference(),
        };
        if !carries {
            return false;
        }
        // A sequence whose own element is an address hands what its slot *held*
        // — a `Vec<&Command>`'s pointer — and that is somebody else's buffer, so
        // nothing a walk over it answers dies with the sequence. It is the same
        // answer the copied-out `Str`/`Bytes`/`Slice` items below take, and it
        // holds for the address-typed items too: a `map` that answers `&x.key`
        // over such a walk projects out of the pointer it was handed, not out of
        // the sequence's own slots.
        // A source whose elements themselves carry an address already holds
        // values copied out of somebody else's storage: a `Vec<(usize, &T)>`
        // materialised from a chain whose `&T` points at the original sequence.
        // Taking its slot's address does not make that reference the slot's own.
        if self.item_carries_an_address(store, self.source.elem(), 0) {
            return false;
        }
        // Over a sequence whose slots hold values, every reference the chain hands
        // — the walk's own `&T` and a `map`'s `&x.key` alike — names a slot of that
        // buffer.
        true
    }

    /// Whether the item, or a member of an aggregate item, is an address. It is
    /// [`ElemTy::is_reference`] one shape wider: `iter().enumerate()`'s item is the
    /// pair `(usize, &T)`, and the address in it names the sequence's slot as
    /// plainly as a bare `&T` does — `vec![1u8, 2].iter().enumerate()` collected
    /// into a vector printed `[(0, 91), (1, 40)]`, the values of freed heap, where
    /// rustc refuses the same program. A shape this walk cannot see answers `false`
    /// only past four layers, so a pair of pairs is still read.
    fn item_carries_an_address(&self, store: &Store, item: ElemTy, depth: u32) -> bool {
        if item.is_reference() {
            return true;
        }
        if depth > 4 {
            return false;
        }
        match item {
            ElemTy::Tuple(index) => match store.tuple_of(index) {
                Some(members) => {
                    let members: Vec<Ty> = members.to_vec();
                    members.iter().any(|member| self.ty_carries_an_address(store, *member, depth + 1))
                }
                None => false,
            },
            // A container or an option is an element by its row, and what the
            // sequence hands is what the row's own members hold: `Vec<&T>` is a
            // sequence of addresses, `Option<(usize, &T)>` an optional one.
            ElemTy::Vec(row) | ElemTy::Option(row) | ElemTy::Array(row) => match store.pointees.get(row as usize) {
                Some(ty) => match ty {
                    Ty::Vec { elem } | Ty::Option { elem } | Ty::Array { elem, .. } => self.ty_carries_an_address(store, elem.ty(store), depth + 1),
                    _ => false,
                },
                None => false,
            },
            _ => false,
        }
    }

    /// The same question at a written type: a tuple's members, an option's payload
    /// and a container's element, all read for the reference an element could hand
    /// out of the temporary they sit in.
    fn ty_carries_an_address(&self, store: &Store, ty: Ty, depth: u32) -> bool {
        if ty.is_reference() {
            return true;
        }
        if depth > 4 {
            return false;
        }
        match ty {
            Ty::Tuple(index) => store
                .tuple_of(index)
                .map(|members| {
                    let members: Vec<Ty> = members.to_vec();
                    members.iter().any(|member| self.ty_carries_an_address(store, *member, depth + 1))
                })
                .unwrap_or(false),
            Ty::Option { elem } | Ty::Vec { elem } | Ty::Array { elem, .. } => self.ty_carries_an_address(store, elem.ty(store), depth + 1),
            _ => false,
        }
    }

    /// The temporary this chain's block declares, when [`Self::escapes`] found one:
    /// its type and the span it was written at.
    fn source_temporary(&self) -> Option<(Ty, Span)> {
        let value = match &self.source {
            Source::Slice { value, .. } => value,
            _ => return None,
        };
        let TExprKind::MakeSlice { place, .. } = &value.kind else { return None };
        self.prelude.iter().find_map(|stmt| match stmt {
            TStmt::Let { local, init } if *local == place.local => init.as_ref().map(|init| (init.ty, init.span)),
            _ => None,
        })
    }

    /// The item types the chain passes through: one before the first step and one
    /// after each, which is what its loops and the vectors between them are typed by.
    fn elems(&self) -> Vec<ElemTy> {
        let mut elems = vec![self.item];
        for step in &self.steps {
            let next = match step {
                Step::Map { to, .. } => *to,
                Step::Copied { to, .. } => *to,
                Step::Flatten { to } => *to,
                Step::Enumerate { tuple } => ElemTy::Tuple(*tuple),
                Step::Zip { tuple, .. } => ElemTy::Tuple(*tuple),
                Step::FlatMap { inner, .. } => *inner,
                Step::FilterMap { to, .. } => *to,
                _ => *elems.last().unwrap_or(&self.item),
            };
            elems.push(next);
        }
        elems
    }
}

/// What a consumer wants from each item.
enum Ask {
    /// Push it into a vector.
    Collect,
    /// Count it.
    Count,
    /// Add it.
    Sum,
    /// Multiply it.
    Product,
    /// Keep the largest one, by the element's own ordering.
    Max,
    /// Keep the smallest one.
    Min,
    /// Call this closure with it.
    ForEach(TExpr),
    /// Remember the last one.
    Last,
    /// Remember the first one.
    Next,
    /// Remember the first one the closure answers `true` for, and stop.
    Find(TExpr),
    /// Call this closure with it and stop at the first `Some` it answers: the
    /// payload that option carries is what the walk hands on.
    FindMap(TExpr, ElemTy),
    /// Carry a value through every item: `fold(init, f)` calls `f(acc, item)`.
    Fold { init: TExpr, f: TExpr },
    /// `try_fold(init, f)`: `f(acc, item)` answers `Option<B>` and the walk stops
    /// at the first `None`. `option` is the `Option<B>` answer and `out` the
    /// element `B` is.
    TryFold { init: TExpr, f: TExpr, option: Ty, out: ElemTy },
    /// Whether any item passes the closure's test, stopping at the first that does.
    Any(TExpr),
    /// Whether every item passes it, stopping at the first that does not.
    All(TExpr),
    /// The position of the first item the closure answers `true` for.
    Position(TExpr),
    /// The position of the last item the closure answers `true` for.
    RPosition(TExpr),
    /// `min_by_key`/`max_by_key`: keep the item whose key is least/greatest.
    ExtremeByKey { f: TExpr, key: Ty, later_wins: bool },
    /// `partition(f)`: split the items into two vectors by the predicate.
    Partition(TExpr),
    /// `unzip()`: split each `(A, B)` item into two vectors.
    Unzip,
}

/// One step after the block's declarations are laid down: each closure and each
/// bound is read from the local that holds it, so neither is evaluated per item.
enum Prepared {
    /// `by_ref` is the reference a closure answered when this build copies the
    /// pointee through it into the element (`|p| &p.x`); a step that keeps the
    /// reference itself answers `None` and needs no dereference.
    Map { f: LocalId, f_ty: Ty, by_ref: Option<Ty> },
    Filter { f: LocalId, f_ty: Ty },
    /// `skip_while`: the predicate and the flag that says it has stopped skipping.
    SkipWhile { f: LocalId, f_ty: Ty, stopped: LocalId },
    /// `filter_map`: the closure and the element its `Some` payload hands on.
    FilterMap { f: LocalId, f_ty: Ty, to: ElemTy },
    Take { n: LocalId, count: LocalId },
    Skip { n: LocalId, count: LocalId },
    /// The index this item is about to be paired with, held in a local of the
    /// block so it survives from one turn of the loop to the next.
    Enumerate { count: LocalId },
    /// `zip`: the collected second sequence and the position in it this item is
    /// paired with.
    Zip { vec: LocalId, elem: ElemTy, index: LocalId },
    /// `cloned`/`copied`: the item read through, into the element it hands on.
    Copied { to: ElemTy },
    /// `flat_map`: the closure and the element each of its sequences holds.
    FlatMap { f: LocalId, f_ty: Ty, inner: ElemTy },
    /// `flatten`: the element the step hands on. The step is a nested loop over the
    /// inner sequence, so it is where the chain materialises: everything before it
    /// is collected into a vector of the inner sequences and the rest of the chain
    /// walks the flattened result (see `run`).
    Flatten { to: ElemTy },
    Rev,
    /// `fuse`: the item is the item before it, so the step is empty.
    Fuse,
}

/// The consumer, once its result has a local.
enum Terminal {
    Collect { out: LocalId },
    /// `collect::<String>()`: the same loop, appending each `char` to a `String`
    /// rather than pushing it into a vector.
    CollectString { out: LocalId },
    /// `collect::<HashSet<T>>()`: insert each item into the set rather than
    /// pushing into a vector.
    CollectSet { out: LocalId },
    /// `collect::<Result<Vec<T>, E>>()`: each item is a `Result<T, E>`, an `Ok`
    /// pushes its payload into the vector and the first `Err` leaves the loop
    /// with that error, so `?` applies to the answer.
    CollectResult {
        out: LocalId,
        result: LocalId,
        failed: LocalId,
        result_def: DefId,
        result_inst: Vec<Ty>,
        result_ty: Ty,
        ok: u32,
        err: u32,
        ok_slot: u32,
        err_slot: u32,
        ok_tag: i128,
        err_tag: i128,
        item_ok_ty: Ty,
        err_ty: Ty,
    },
    Count { n: LocalId },
    Sum { acc: LocalId },
    /// `product`: the accumulator `sum` carries, multiplied into instead.
    Product { acc: LocalId },
    /// `max`/`min`: the answer, the best item seen so far, and whether one has
    /// been. `later_wins` is the tie rule — rustc's `max` keeps the **last**
    /// maximal element and its `min` the **first** minimal one, so the
    /// comparison that replaces the accumulator is not the same one for both.
    Best { r: LocalId, best: LocalId, seen: LocalId, later_wins: bool },
    ForEach { f: LocalId, f_ty: Ty },
    Last { r: LocalId },
    Next { r: LocalId },
    Find { r: LocalId, f: LocalId, f_ty: Ty },
    /// `find_map`: the answer the walk starts at (`None`), the closure, and the
    /// element the closure's `Some` payload carries.
    FindMap { r: LocalId, f: LocalId, f_ty: Ty, to: ElemTy },
    /// The accumulator `fold` carries, and the closure that steps it.
    Fold { acc: LocalId, f: LocalId, f_ty: Ty },
    /// `try_fold`: the accumulator, the answer's option, the closure and the
    /// element that option carries.
    TryFold { acc: LocalId, r: LocalId, f: LocalId, f_ty: Ty, out: ElemTy },
    /// The answer `any`/`all` starts at and the closure that can turn it over.
    Any { r: LocalId, f: LocalId, f_ty: Ty },
    All { r: LocalId, f: LocalId, f_ty: Ty },
    /// The answer `position` starts at (no item yet), the test, and the counter
    /// it answers with. `last` keeps scanning after a hit and overwrites it.
    Position { r: LocalId, f: LocalId, f_ty: Ty, count: LocalId, last: bool },
    /// `min_by_key`/`max_by_key`: the selected item, its key, and the closure.
    BestByKey { r: LocalId, best: LocalId, best_key: LocalId, seen: LocalId, f: LocalId, f_ty: Ty, key: Ty, later_wins: bool },
    /// `partition`: the two vectors the predicate splits the items into.
    Partition { left: LocalId, right: LocalId, f: LocalId, f_ty: Ty },
    /// `unzip`: the two vectors the `(A, B)` items split into.
    Unzip { left: LocalId, right: LocalId, first_ty: Ty, second_ty: Ty },
}

/// What a `collect::<Result<Vec<T>, E>>()` target and a chain of `Result<T, E>`
/// items say the terminal needs: the result type it builds and the two variant
/// slots it tests and reads.
struct ResultCollectPlan {
    def: DefId,
    inst: Vec<Ty>,
    ty: Ty,
    ok: u32,
    err: u32,
    ok_slot: u32,
    err_slot: u32,
    ok_tag: i128,
    err_tag: i128,
    ok_elem: ElemTy,
    vec_ty: Ty,
    item_ok_ty: Ty,
    err_ty: Ty,
}

/// What a loop walks: the chain's own source, or the vector `rev` materialised.
enum Input {
    Source(Source),
    Vec { local: LocalId, elem: ElemTy },
}

impl<'a> Checker<'a> {
    /// One iterator call whose receiver is a chain written at this expression.
    ///
    /// This is the fused path: `v.iter().map(f).take(2).sum()` is one loop and `f`
    /// runs twice. It is entered only when the chain is rooted at a name whose type
    /// is a sequence, so a user type with a method called `map` is never read as an
    /// adapter: the root is probed from the binding's own type, which reports
    /// nothing and evaluates nothing.
    /// An adapter or consumer written on a range (`(0..n).find(..)`,
    /// `(0..n).sum()`): the bounds are checked exactly as a `for` over the
    /// same range checks them, and the chain then walks the counter a
    /// `for` would. A range with no start or no end refuses here as it
    /// does there.
    pub(crate) fn range_chain_call(
        &mut self,
        receiver: &ExprTree,
        name: &str,
        written: &[TySrc],
        args: &[ExprTree],
        span: Span,
        expected: Option<Ty>,
    ) -> Result<Option<TExpr>, ()> {
        let ExprKind::Range { start, end, inclusive } = &receiver.kind else { return Ok(None) };
        if !is_iter_name(name) {
            return Ok(None);
        }
        // `(0usize..).map(f)` is an unbounded walk consumed one item at a time
        // (`quote`'s repetition interpolation): keep it lazy as `core::iter::RangeMap`
        // rather than trying to materialise an endless vector.
        if name == "map" && args.len() == 1 && written.is_empty() && start.is_some() && end.is_none() {
            let start_expr = start.as_ref().expect("checked start");
            let mut counter = self.check_expr(start_expr, None)?;
            let var_ty = self.representative(counter.ty);
            if !matches!(var_ty, Ty::Int(_) | Ty::IntVar(_)) {
                refusal(self.diags, span, &format!("an iterator over a range of `{}`", self.shown(var_ty)));
                return Err(());
            }
            let width = match var_ty {
                Ty::IntVar(_) => {
                    let _ = self.unify(var_ty, Ty::Int(IntTy::I32));
                    Ty::Int(IntTy::I32)
                }
                other => other,
            };
            counter = self.coerce(span, width, counter)?;
            let _ = inclusive;
            let want = FnSig { unsafety: false, params: vec![width], ret: self.fresh_generic(span) };
            let (f, _ret) = self.iter_closure(&args[0], &want, None, span)?;
            let f_ty = f.ty;
            let Some(template) = self.iteration_trait("RangeMap") else {
                refusal(self.diags, span, "the shipped `core::iter::RangeMap` is missing");
                return Err(());
            };
            let Some(def) = self.res.instantiate(self.store, template, &[f_ty]) else {
                refusal(self.diags, span, "a `RangeMap` whose closure type did not settle");
                return Err(());
            };
            return Ok(Some(TExpr {
                ty: Ty::Adt(def),
                span,
                kind: TExprKind::Struct { def, inst: vec![f_ty], variant: None, fields: vec![counter, f] },
            }));
        }
        let Some(mut source) = self.range_source(receiver, span)? else {
            return Ok(None);
        };
        let Source::Range { start, elem, .. } = &mut source else { unreachable!("a range source is a range") };
        let var_ty = self.representative(start.ty);
        // `into_iter` materialises the range into a vector of its element
        // type, and an open integer variable does not name one: the value
        // path refuses the range by name rather than letting
        // `Vec<{integer}>` reach codegen. A consumer (`(0..=n).find(..)`)
        // needs no element type of its own and is left to the chain.
        if name == "into_iter" && matches!(var_ty, Ty::IntVar(_)) {
            return Ok(None);
        }
        // `rev` materialises too — it reverses a vector, not the counter — so an
        // unsuffixed range's open integer has to become the width rustc gives it
        // before the vector is built. Without this `(0..3).rev()` reached codegen
        // as an open `Vec<{integer}>` and was answered with `BUSTY001`, the code
        // that means the compiler broke, on a program rustc runs.
        if name == "rev" && matches!(var_ty, Ty::IntVar(_)) && self.unify(var_ty, Ty::Int(IntTy::I32)).is_some() {
            *elem = ElemTy::Int(IntTy::I32);
        }
        let elem = *elem;
        let chain = Chain { source, item: elem, steps: Vec::new(), prelude: Vec::new(), bound: None };
        self.apply_iter(name, chain, written, args, span, expected).map(Some)
    }

    pub(crate) fn iter_chain_call(
        &mut self,
        receiver: &ExprTree,
        name: &str,
        written: &[TySrc],
        args: &[ExprTree],
        span: Span,
        expected: Option<Ty>,
    ) -> Result<Option<TExpr>, ()> {
        // A chain's receiver is a call, never a bare name: `v.iter().map(f)` is one
        // loop, while `it.count()` on a name is the value path below, where a `Vec`
        // this build's iterator is has the consumer as a method of its own.
        if !is_iter_name(name) || !matches!(receiver.kind, ExprKind::MethodCall(_)) || !self.chain_rooted(receiver) {
            return Ok(None);
        }
        let mut prelude = Vec::new();
        let Some(mut chain) = self.chain_of(&mut prelude, receiver, expected)? else { return Ok(None) };
        chain.prelude = prelude;
        self.apply_iter(name, chain, written, args, span, expected).map(Some)
    }

    /// `s.iter()` where `s` is a sequence in a place and the position names
    /// `core::slice::Iter<T>`: the shipped type, built as the two-field value it
    /// is — a view of the sequence and the offset nought.
    ///
    /// A slice receiver is already the view. An array or a vector is viewed through
    /// the place that holds it, which is why a receiver with no place of its own is
    /// left to the materialising path below: the iterator borrows, so it would
    /// borrow a temporary that dies with the call.
    fn slice_iter_value(&mut self, receiver: TExpr, expected: Option<Ty>, span: Span) -> Result<Option<TExpr>, ()> {
        let Some(def) = self.res.builtins.slice_iter else { return Ok(None) };
        // The position names the type when it writes `slice::Iter<T>`; a position
        // that names nothing still gets rustc's answer, because `.iter()` answers
        // a `slice::Iter` there too and the demand for one arrives at the *use* —
        // `let it = v.iter();` then `let x: slice::Iter<_> = it;`, a field, an
        // argument. Answering the materialised copy instead was a wrong type
        // rather than a refusal: it reached an `E0308` one statement later, about
        // the iterator rather than the sequence.
        //
        // A position that names some *other* type keeps the lowering it had, which
        // is what the builtin derives need: their expansions write `.iter()` in
        // positions whose demand is an adapter's, not a `slice::Iter`.
        let demanded = expected.map(|ty| self.representative(ty));
        let want = demanded.and_then(|ty| {
            let (template, args) = self.res.decompose(ty)?;
            (template == def && args.len() == 1).then(|| args[0])
        });
        if demanded.is_some() && want.is_none() {
            return Ok(None);
        }
        let place_of = |value: &TExpr| -> Option<TPlace> {
            match &value.kind {
                TExprKind::Local(local) => Some(place(*local)),
                TExprKind::Read { place } => Some(place.clone()),
                _ => None,
            }
        };
        let sequence = self.representative(receiver.ty);
        let (elem, view) = match sequence {
            Ty::Slice { elem, .. } => (elem, receiver),
            Ty::Array { elem, len } => {
                let Some(place) = place_of(&receiver) else { return Ok(None) };
                let view = TExpr {
                    ty: Ty::Slice { elem, mutable: false, raw: false },
                    span,
                    kind: TExprKind::MakeSlice { place, mutable: false, elem, len },
                };
                (elem, view)
            }
            Ty::Vec { elem } => {
                let Some(place) = place_of(&receiver) else { return Ok(None) };
                let view = TExpr {
                    ty: Ty::Slice { elem, mutable: false, raw: false },
                    span,
                    kind: TExprKind::MakeSlice { place, mutable: false, elem, len: 0 },
                };
                (elem, view)
            }
            _ => return Ok(None),
        };
        let elem_ty = elem.ty(self.store);
        let Some(inst) = self.res.instantiate(&mut *self.store, def, &[elem_ty]) else {
            refusal(
                self.diags,
                span,
                &format!("an iterator over `{}` (the instantiation does not settle)", self.shown(sequence)),
            );
            return Err(());
        };
        // A mismatch is between the two iterator *types*, which is what rustc
        // reports and what the program wrote: `expected `Iter<char>`, found
        // `Iter<u8>``. Naming the elements instead reads `expected `char`, found
        // `u8``, a sentence about a type the signature never mentioned.
        if let Some(want) = want {
            let want = self.representative(want);
            if elem_ty != want && self.unify(elem_ty, want).is_none() {
                let message = format!(
                    "mismatched types: expected `slice::Iter<{}>`, found `slice::Iter<{}>`",
                    self.shown(want),
                    self.shown(elem_ty)
                );
                self.diags.error(Code::TYPE_MISMATCH, span, message);
                return Err(());
            }
        }
        let at = TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Int(0) };
        let end = TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Len(Box::new(view.clone())) };
        Ok(Some(TExpr {
            ty: Ty::Adt(inst),
            span,
            kind: TExprKind::Struct { def, inst: vec![elem_ty], variant: None, fields: vec![view, at, end] },
        }))
    }

    /// `v.iter_mut()` takes the sequence by `&mut`, so the receiver has to be
    /// `v.iter_mut()` when the position names `core::slice::IterMut`: the mutable
    /// sibling of [`Self::slice_iter_value`], carrying a `&mut [T]` view and the
    /// same cursor.
    fn slice_iter_mut_value(&mut self, receiver: TExpr, expected: Option<Ty>, span: Span) -> Result<Option<TExpr>, ()> {
        let Some(def) = self.res.builtins.slice_iter_mut else { return Ok(None) };
        let demanded = expected.map(|ty| self.representative(ty));
        let want = demanded.and_then(|ty| {
            let (template, args) = self.res.decompose(ty)?;
            (template == def && args.len() == 1).then(|| args[0])
        });
        if demanded.is_some() && want.is_none() {
            return Ok(None);
        }
        let place_of = |value: &TExpr| -> Option<TPlace> {
            match &value.kind {
                TExprKind::Local(local) => Some(place(*local)),
                TExprKind::Read { place } => Some(place.clone()),
                _ => None,
            }
        };
        let sequence = self.representative(receiver.ty);
        let (elem, view) = match sequence {
            Ty::Slice { elem, mutable: true, .. } => (elem, receiver),
            Ty::Vec { elem } => {
                let Some(place) = place_of(&receiver) else { return Ok(None) };
                let view = TExpr {
                    ty: Ty::Slice { elem, mutable: true, raw: false },
                    span,
                    kind: TExprKind::MakeSlice { place, mutable: true, elem, len: 0 },
                };
                (elem, view)
            }
            Ty::Array { elem, len } => {
                let Some(place) = place_of(&receiver) else { return Ok(None) };
                let view = TExpr {
                    ty: Ty::Slice { elem, mutable: true, raw: false },
                    span,
                    kind: TExprKind::MakeSlice { place, mutable: true, elem, len },
                };
                (elem, view)
            }
            _ => return Ok(None),
        };
        let elem_ty = elem.ty(self.store);
        let Some(inst) = self.res.instantiate(&mut *self.store, def, &[elem_ty]) else {
            refusal(
                self.diags,
                span,
                &format!("an iterator over `{}` (the instantiation does not settle)", self.shown(sequence)),
            );
            return Err(());
        };
        if let Some(want) = want {
            let want = self.representative(want);
            if elem_ty != want && self.unify(elem_ty, want).is_none() {
                let message = format!(
                    "mismatched types: expected `slice::IterMut<{}>`, found `slice::IterMut<{}>`",
                    self.shown(want),
                    self.shown(elem_ty)
                );
                self.diags.error(Code::TYPE_MISMATCH, span, message);
                return Err(());
            }
        }
        let at = TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Int(0) };
        let end = TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Len(Box::new(view.clone())) };
        Ok(Some(TExpr {
            ty: Ty::Adt(inst),
            span,
            kind: TExprKind::Struct { def, inst: vec![elem_ty], variant: None, fields: vec![view, at, end] },
        }))
    }

    /// `v.iter_mut()` takes the sequence by `&mut`, so the receiver has to be
    /// writable — rustc's E0596 on a binding that is not `mut`, its E0594 on a
    /// place behind a `&`. The `for` head asks the same question of the same place
    /// (`check_for`); this is that question for the chain spelling. A receiver the
    /// expression *builds* (`vec![1, 2].iter_mut()`) has no binding to ask about,
    /// exactly as rustc allows the write's target to be a temporary.
    fn iter_mut_receiver_writable(&mut self, receiver: &TExpr, span: Span) -> Result<(), ()> {
        let place = match &receiver.kind {
            TExprKind::Local(local) => place(*local),
            TExprKind::Read { place } => place.clone(),
            _ => return Ok(()),
        };
        self.check_place_can_write(&place, span, false)
    }

    /// One iterator call on a receiver already checked: `iter`/`into_iter` over a
    /// sequence value, or an adapter or a consumer over this build's iterator — a
    /// vector, or the materialised chain a name was bound to.
    pub(crate) fn iter_value_call(
        &mut self,
        receiver: TExpr,
        name: &str,
        written: &[TySrc],
        args: &[ExprTree],
        span: Span,
        expected: Option<Ty>,
    ) -> Result<Option<TExpr>, ()> {
        // `iter_mut` on a sequence is a walk this build answers: the chain's item
        // is the element's own address, and `Source::Slice`'s `mutable` is what
        // makes that item `&mut T` rather than `&T`, so a write through it reaches
        // the sequence. The receiver has to be writable first, exactly as the `for`
        // loop's `v.iter_mut()` head asks (`check_for`). A `for` loop over the same
        // call is a different walk — it binds the elements by address and writes
        // them in place — and `check_for` lowers it before this point.
        // A sequence behind a counted handle — `self.inner.iter()` on an
        // `Rc<Vec<T>>`, which is proc-macro2's `RcVec::iter` — is the value the
        // handle's pointer word names: `(*rc).iter()`, read where the value lives
        // rather than copied out of it. `iter` alone takes this door, because it
        // is the one name the *sequence* declares: an adapter or a consumer
        // (`r.count()`, `r.map(f)`) is an `Iterator` method, and an `Rc<Vec<T>>`
        // is not an iterator — rustc's `E0599` is the right answer to those, and
        // answering them as a walk over the pointee accepted programs rustc
        // refuses. `into_iter()` is the same kind of name in the other direction:
        // it is rustc's `E0507`, and a borrowed walk would hand `&T` where rustc
        // refuses the program.
        // The sequence's own names take the same door: `first`, `last`,
        // `as_slice` and `to_vec` are declared on `[T]`, reached through the same
        // `Deref`, and the view they read is the same place. They are borrows
        // (and one copy), so a handle a program holds answers them exactly where
        // `iter` does; a receiver the expression *builds* still has no place and
        // falls through to the refusal that names that.
        if args.is_empty() && written.is_empty() && matches!(name, "iter" | "first" | "last" | "as_slice" | "to_vec") {
            if let Some((place, target)) = self.behind_smart_pointer(&receiver) {
                if matches!(self.representative(target), Ty::Slice { .. } | Ty::Array { .. } | Ty::Vec { .. }) {
                    let value = TExpr { ty: target, span, kind: TExprKind::Read { place: place.clone() } };
                    if name == "iter" {
                        return self.iter_value_call(value, name, written, args, span, expected);
                    }
                    // A `Vec`'s four are answered from its own three words, the
                    // same call the vector's dispatch makes on a receiver written
                    // as one (`whole_sequence_call`); the element type is the row's.
                    let answered = match self.representative(target) {
                        Ty::Vec { elem } => Some(self.whole_sequence_call(name, place, elem, target, span, None)?),
                        _ => self.slice_sequence_call(name, value, span)?,
                    };
                    if let Some(answered) = answered {
                        return Ok(Some(answered));
                    }
                }
            }
        }
        if name == "iter" && args.is_empty() && written.is_empty() {
            let named_walk = expected.is_some_and(|ty| self.btree_walk_of(self.representative(ty)).is_some());
            if !named_walk {
                if let Some(chain) = self.btreeset_iter_chain(receiver.clone(), span)? {
                    return self.apply_iter(name, chain, written, args, span, expected).map(Some);
                }
            }
        }
        let sequence = matches!(
            self.representative(receiver.ty),
            Ty::Slice { .. } | Ty::Array { .. } | Ty::Vec { .. }
        );
        if sequence && name == "iter_mut" {
            self.iter_mut_receiver_writable(&receiver, span)?;
        }
        // `s.iter()` on a sequence in a place answers the shipped
        // `core::slice::Iter` where the position names that type, and
        // `v.into_iter()` answers the shipped `alloc::vec::IntoIter` the same way,
        // rather than a materialised copy of the sequence or the moved vector:
        // they are different types, and a caller that writes rustc's answer in a
        // signature (`fn iter(&self) -> slice::Iter<T>`, which proc-macro2's
        // `RcVec` and syn's `Punctuated` both do) demands the one rustc's
        // `.iter()` has.
        if name == "iter" {
            if let Some(value) = self.slice_iter_value(receiver.clone(), expected, span)? {
                return Ok(Some(value));
            }
        }
        if name == "iter_mut" {
            if let Some(value) = self.slice_iter_mut_value(receiver.clone(), expected, span)? {
                return Ok(Some(value));
            }
        }
        if name == "into_iter" {
            if let Some(value) = self.array_into_iter_value(receiver.clone(), expected, span)? {
                return Ok(Some(value));
            }
            if let Some(value) = self.vec_into_iter_value(receiver.clone(), expected, span)? {
                return Ok(Some(value));
            }
        }
        // A range held in a binding (`let s = 1..5; s.sum()`): rustc's `Range<T>`
        // is an `Iterator`, so every adapter and consumer answers on it as it does
        // on the range written at the receiver. `iter` and `iter_mut` are not
        // `Iterator` names and `next` advances a binding, which a walk over two
        // read endpoints cannot, so those three stay with the lookup below — which
        // is what rustc reports for the first two.
        if name != "iter" && name != "next" && (name == "into_iter" || is_adapter(name) || is_consumer(name)) {
            if let Some(source) = self.range_value_source(&receiver, span)? {
                let item = self.item_of(&source, span)?;
                let chain = Chain { source, item, steps: Vec::new(), prelude: Vec::new(), bound: None };
                return self.apply_iter(name, chain, written, args, span, expected).map(Some);
            }
        }
        // `it.into_iter()` on a **type parameter** answers the projection its
        // declaration promises: `I: IntoIterator` gives
        // `<I as IntoIterator>::IntoIter`, and that is the type whose `Iterator`
        // bound declares `map`, `next`, `for_each` and the rest. Answering the
        // parameter instead — which is what this arm did — erases the only fact the
        // next call in a chain needs, so `streams.into_iter().map(f)` found no `map`
        // at all and every generic body that chains over its own parameter was
        // withheld. The projection is answered as a type and never as a value: the
        // call is a type-level answer at this position, and the walk below is the
        // one that lowers a sequence.
        if name == "into_iter" {
            if let Some(projected) = self.param_into_iter_projection(&receiver)? {
                self.iter_no_args(args, span)?;
                return Ok(Some(projected));
            }
        }
        // `it.into_iter()` where `it` is an iterator: rustc's blanket
        // `impl<I: Iterator> IntoIterator for I` answers the value itself, and that
        // is the rule `Resolution::implements` already applies to the *bound*
        // (`I: IntoIterator` holds of a type that is `Iterator`). The bound and the
        // call are one rule and only the bound side was written, so proc-macro2's
        // `Debug for IntoIter` — `f.debug_list().entries(self.clone())`, whose body
        // asks `iterable.into_iter()` of its `I` — refused a method rustc has.
        // Every sequence is answered above; what reaches here is a type whose own
        // `Iterator` impl is the whole of it.
        if name == "into_iter"
            && !matches!(self.representative(receiver.ty), Ty::Slice { .. } | Ty::Array { .. } | Ty::Vec { .. })
            && self.answers_into_iter(&receiver)
        {
            return Ok(Some(receiver));
        }
        // An adapter or consumer on a value whose type is a parameter that
        // *declares* it iterates: `I: IntoIterator<Item = T>`, whose `into_iter` gave
        // the receiver back one rule above. rustc answers the walk through the
        // projection's own declared bound (`type IntoIter: Iterator<Item =
        // Self::Item>`), and this build's model of that walk is the sequence the
        // declaration's parameter stands for — so the chain is the chain over that
        // sequence, with the item the bound wrote. `proc_macro2`'s
        // `tokens.into_iter().for_each(..)` and `streams.into_iter().flatten()` are
        // the shape, and without this the call is `E0599 no method named` about a
        // method rustc finds. `iter`, `iter_mut` and `next` are not taken here:
        // they are the sequence's own names and the value's, not an `Iterator`
        // method the bound promises.
        if name != "iter" && name != "iter_mut" && name != "next"
            && matches!(self.representative(receiver.ty), Ty::Param(_))
            && (is_adapter(name) || is_consumer(name))
        {
            if let Some(item) = self.declared_item_of_param(receiver.ty) {
                if let Some(elem) = ElemTy::of(self.store, item) {
                    let source = Source::Vec { value: receiver, elem };
                    let chain = Chain { source, item: elem, steps: Vec::new(), prelude: Vec::new(), bound: None };
                    return self.apply_iter(name, chain, written, args, span, expected).map(Some);
                }
            }
        }
        let mut prelude = Vec::new();
        let chain = match name {
            "iter" | "into_iter" | "iter_mut" => {
                let writable_check = (name == "iter_mut").then(|| receiver.clone());
                match self.sequence_source(&mut prelude, receiver, name == "into_iter", name == "iter_mut", span)? {
                    Some(source) => {
                        if let Some(receiver) = writable_check {
                            self.iter_mut_receiver_writable(&receiver, span)?;
                        }
                        let item = self.item_of(&source, span)?;
                        Chain { source, item, steps: Vec::new(), prelude, bound: None }
                    }
                    // Not a sequence: the ordinary method lookup reports whatever it is.
                    None => return Ok(None),
                }
            }
            _ if is_adapter(name) || is_consumer(name) || self.chain_over_a_shipped_walk(name, &receiver) => match self.representative(receiver.ty) {
                // `last` is not a `Vec`'s iterator consumer here: `v.last()` in
                // rustc is `[T]::last` reached by deref, and its answer is an
                // `Option<&T>` over the element where it sits. The iterator's
                // `last` is a copy of the element, which is `v.iter().last()`'s
                // answer and stays that path's — a chain carried to a vector.
                Ty::Vec { .. } if name == "last" => return Ok(None),
                // `.collect()` on a materialised `String` is that text handed on,
                // by the same rule the vector case below uses: the chain under it
                // built the text because this position asked for it, so gathering
                // it again would be a second owner of the buffer. A `String` bound
                // to a name is not this shape, and `s.collect()` stays the
                // missing method rustc reports.
                Ty::String if name == "collect" => {
                    self.iter_no_args(args, span)?;
                    if !matches!(receiver.kind, TExprKind::Block(_)) {
                        return Ok(None);
                    }
                    return Ok(Some(TExpr { ty: Ty::String, span, kind: receiver.kind }));
                }
                // `.collect()` on the `Result<Vec<T>, E>` a chain above lowered is
                // that result handed on: the collection written at this call
                // reached the chain under it as the expected type, so gathering
                // again would be a second collection. A `Result` bound to a name
                // keeps the missing method rustc reports.
                Ty::App(_) | Ty::Adt(_) if name == "collect" && self.is_chain_result(&receiver) => {
                    self.iter_no_args(args, span)?;
                    return Ok(Some(receiver));
                }
                // `.collect()` on a vector value is that vector handed on, moved.
                // The sequence was materialised by the adapter below it — an
                // iterator bound to a name is materialised where it is bound — so
                // what a `collect` above it gathers is a finished sequence, and
                // rustc never reaches this shape at all (its `Map` is still an
                // iterator). Gathering it means carrying the same buffer with the
                // same elements in the same order: a loop over it would read each
                // element out of a slot the source still releases, which is two
                // owners of one buffer for an element that owns one. One binding,
                // emptied into the answer, is the move rustc's `IntoIterator for
                // Vec<T>` makes.
                // The move is for an element that owns a buffer: that is the one
                // the loop below cannot read out of its slot without a second owner.
                // Elements that copy are gathered by the ordinary path, which walks
                // the sequence and keeps its binding, the answer `[1, 2, 3]
                // .into_iter().collect()` has always had.
                Ty::Vec { elem }
                    if name == "collect"
                        && matches!(expected.map(|ty| self.representative(ty)), None | Some(Ty::Vec { .. }))
                        && (self.copy_is_a_second_owner(elem.ty(self.store), 0)
                            // A vector a value *built* — `Some(4).into_iter()`, the block
                            // a chain above lowered — is nobody else's either, and handing
                            // it on is what keeps a chain over `&T` items out of a walk it
                            // would have to read a temporary for.
                            || matches!(
                                receiver.kind,
                                TExprKind::Block(_) | TExprKind::OptionIntoIter { .. } | TExprKind::VecDrain { .. } | TExprKind::VecChain { .. }
                            )) =>
                {
                    self.iter_no_args(args, span)?;
                    match &receiver.kind {
                        TExprKind::Local(local) => self.locals[*local as usize].moved = true,
                        TExprKind::Read { place } if place.projections.is_empty() => {
                            self.locals[place.local as usize].moved = true;
                        }
                        // The block an adapter above already lowered: its own tail
                        // local is marked moved where the block is built, so the
                        // buffer travels with the value and no frame releases it
                        // twice.
                        TExprKind::Block(_) | TExprKind::OptionIntoIter { .. } | TExprKind::VecDrain { .. } | TExprKind::VecChain { .. } => {}
                        // A sequence with no binding of its own: it is read where it
                        // sits by the ordinary path, which is the answer for an
                        // element that copies. An owning element in that shape keeps
                        // refusing, by name, rather than being copied.
                        _ => return Ok(None),
                    }
                    let ty = Ty::Vec { elem };
                    return Ok(Some(TExpr { ty, span, kind: receiver.kind }));
                }
                Ty::Vec { elem } => {

                    let bound = match &receiver.kind {
                        TExprKind::Local(local) => Some(place(*local)),
                        TExprKind::Read { place } => Some(place.clone()),
                        _ => None,
                    };
                    // A vector bound to a name whose element owns a buffer is this
                    // build's *owned* iterator: `let it = v.into_iter()` binds the
                    // vector itself, so an adapter above it reads each element out
                    // of its slot rather than borrowing it, and the binding is
                    // spent. A chain over a borrowed sequence materialises into a
                    // vector of the addresses it hands on, so its element never owns
                    // one, and an element that copies is read where it sits either
                    // way — which leaves `it.map(..)` over a `Vec<&T>` exactly as it
                    // was. A consumer keeps the borrowing source: `next` takes from
                    // the front of the binding through `take_first`, which needs the
                    // binding still whole.
                    // The vector a chain above this one built — `vec![…].into_iter()
                    // .count()`, `let it = xs.iter().collect::<Vec<_>>().into_iter()`
                    // — is nobody else's: the block an inner chain lowered declares
                    // it, marks it moved and answers it. Walking it by borrow would
                    // hand a closure a copy of an element that owns a buffer, so the
                    // buffer is taken over exactly as `v.into_iter()` takes a name's.
                    //
                    // Every walk of this build's iterator value hands each element
                    // *out* of the buffer — an adapter to its next step, a consumer
                    // to its terminal — so an element that owns a buffer has two
                    // owners the moment the walk borrows the sequence: the turn's
                    // binding frees the item it was handed and the buffer frees it
                    // again. rustc's `IntoIter<T>` yields its items by move, so the
                    // walk takes the buffer over. That is every consumer and not just
                    // the adapters the first version of this rule named: `it.count()`
                    // and `it.any(..)` over a `Vec<String>` freed every element twice
                    // and aborted in `free()`, and so did `f(..).map(..)` where the
                    // sequence was a call's answer rather than a name (`Self::
                    // possible_values().map(..).collect()`). A value nobody names is
                    // taken over wherever it was written; a binding is spent, as
                    // `v.into_iter()` spends it — `next` alone keeps it whole,
                    // because it steps the binding through `take_first`.
                    //
                    // The question is whether the element's own words name a
                    // buffer, which is `holds_buffer`'s and not the copy question
                    // beside the adapters: that one recurses into a `Vec`'s element
                    // and answers `false` for `Vec<u8>`, where a chain copying a
                    // wider element wants exactly that answer and a walk handing the
                    // element on does not — `impl Iterator<Item = Vec<u8>>` freed
                    // every row twice under it.
                    let by_move = matches!(receiver.kind, TExprKind::Block(_))
                        || (self.holds_buffer(elem.ty(self.store)) && (bound.is_none() || !matches!(name, "next" | "peek")));
                    let mut source = self.vec_source(&mut prelude, &receiver, elem, by_move, false, span)?;
                    // A vector an adapter walks *is* this build's iterator, and its
                    // elements are already the items: `let it = v.iter();` binds the
                    // chain's items, so `it.map(..)` over a `Vec<&i64>` hands `&i64`
                    // — rustc's `slice::Iter<i64>`, whose item that is — and not the
                    // address of the address the collection happens to hold. The
                    // source's elements are read as values here; `v.iter()` on a
                    // sequence of data is the arm that addresses them.
                    if let Source::Slice { borrowed, .. } = &mut source {
                        *borrowed = false;
                    }
                    let item = match (&bound, name) {
                        (Some(_), "next") => elem,
                        _ => self.item_of(&source, span)?,
                    };
                    Chain { source, item, steps: Vec::new(), prelude, bound }
                }
                // A shipped iterator value is a head: the sequence is the value's
                // own cursor, so every adapter and consumer above it applies to the
                // item its `next()` answers. That is a text iterator, and equally
                // the two sequences a program can name as types — `slice::Iter`
                // and `alloc::vec::IntoIter`, which `.iter()` and `.into_iter()`
                // now answer wherever rustc answers them. Without this arm an
                // adapter over a bound iterator was `E0599` on the shipped type,
                // which is why the answer type and this walk are one change.
                //
                // The stateful names are the exception when the receiver is a place:
                // `it.next()` on a name must *advance* that name, which the type's own
                // `next(&mut self)` does and a chain over a copy of the value cannot —
                // reading the first item out of the copy a second time answers the same
                // item forever. A value written at an expression has no binding to
                // advance, so `"ab".chars().next()` keeps the chain's answer, which is
                // its first item.
                // An applied type whose arguments are still open is the same
                // value as the instantiation it settles to — `iter::once(5i32)`
                // answers `Once<{integer}>` while the body is being checked — so
                // the conflation is the instantiation, and an argument that does
                // not settle leaves the ordinary lookup to report the name.
                // A projection is a head: `<I as IntoIterator>::IntoIter` is what
                // `into_iter()` answers on a parameter, and every adapter and
                // consumer above it is the same one a sequence's is. The item is the
                // one the source's declaration writes, which is the only place it
                // exists — no impl names it for a type this build has not settled.
                Ty::Assoc(id) => {
                    // A stateful consumer on the binding a `for` loop's head made is
                    // the declaration's own `next(&mut self)`: the walk below
                    // materialises a copy, and stepping a copy never advances the
                    // binding. The ordinary lookup answers it as the bound call it
                    // is. Only the loop's own synthetic binding is taken here — a
                    // written `it.next()` keeps the walk it had.
                    let loop_local = match &receiver.kind {
                        TExprKind::Local(local) => Some(*local),
                        TExprKind::Read { place } if place.projections.is_empty() => Some(place.local),
                        _ => None,
                    };
                    let loop_iterator = loop_local.is_some_and(|local| {
                        self.locals.get(local as usize).is_some_and(|decl| decl.name == "<the iterator of this for loop>")
                    });
                    if loop_iterator && matches!(name, "next" | "next_back" | "nth" | "nth_back" | "last" | "count") {
                        return Ok(None);
                    }
                    let Some(row) = self.res.projection_row(id) else { return Ok(None) };
                    let (row_trait, self_ty) = (row.trait_def, row.self_ty);
                    let Some(into_iterator) = self.res.prelude_trait_def(&mut *self.store, "IntoIterator") else {
                        return Ok(None);
                    };
                    if row_trait != into_iterator {
                        return Ok(None);
                    }
                    let Some(item) = self.declared_item_of(self_ty) else { return Ok(None) };
                    let Some(elem) = ElemTy::of(self.store, item) else { return Ok(None) };
                    // The method the call reached on this projection — `next` for a
                    // consumer, `for_each`/`fold` for one that takes a closure — is a
                    // row of `Iterator`'s **declaration**, and that is what the walk
                    // steps because nothing here has a concrete type to resolve an
                    // impl from.
                    let Some(iterator) = self.res.prelude_trait_def(&mut *self.store, "Iterator") else { return Ok(None) };
                    let found = match self.res.nearest_declared_method(&[iterator], "next") {
                        busty_resolve::NearestDeclared::One(trait_def, slot, method) => (trait_def, slot, method),
                        _ => return Ok(None),
                    };
                    let (trait_def, slot, method) = found;
                    let source = Source::Projection { value: receiver.clone(), elem, trait_def, slot, method: Box::new(method) };
                    let item = self.item_of(&source, span)?;
                    Chain { source, item, steps: Vec::new(), prelude: Vec::new(), bound: None }
                }
                Ty::Adt(_) | Ty::App(_) => {
                    let Some((template, args)) = self.res.decompose(self.representative(receiver.ty)) else { return Ok(None) };
                    let Some(def) = self.res.instantiate(&mut *self.store, template, &args) else { return Ok(None) };
                    // A type whose instantiation is still open is no head at all: the
                    // call it indexes is the ordinary one, which reports rustc's
                    // unsatisfied bound — `Backwards<Plain>` names `impl<I: Iterator>
                    // Iterator for Backwards<I>` and `Plain` is not one, so the answer
                    // is E0599 about a method that exists, never a projection this
                    // build cannot read (`errors/iter_impl_bound_unmet`).
                    if !self.res.is_closed(Ty::Adt(def)) {
                        return Ok(None);
                    }
                    // A crate's own `impl Iterator` is a head too: anyhow's
                    // `Chain::skip(1)` is over the crate's two-element walk, and
                    // rustc resolves `skip` through the trait's provided method.
                    // The item is the impl's own `Item` binding, so the walk steps
                    // the type's `next()` exactly as a shipped cursor's.
                    let mut declared = false;
                    let elem = match self.text_iterator_elem(def) {
                        Some(elem) => Some(elem),
                        None => match self.named_walk_elem(receiver.ty) {
                            Some(elem) => Some(elem),
                            None => match self.declared_iterator_elem(receiver.ty, name, span)? {
                                Some(elem) => {
                                    declared = true;
                                    Some(elem)
                                }
                                None => None,
                            },
                        },
                    };
                    let Some(elem) = elem else { return Ok(None) };
                    let place_receiver = matches!(&receiver.kind, TExprKind::Local(_) | TExprKind::Read { .. });
                    if place_receiver && matches!(name, "next" | "next_back" | "nth" | "nth_back" | "last" | "count") {
                        return Ok(None);
                    }
                    // An adapter written on a crate's own iterator takes it by value
                    // in rustc — `chain.skip(1)` consumes `chain` — so the binding is
                    // spent and the walk owns the value. A chain over a copy would
                    // leave two owners of anything the iterator holds.
                    let receiver = match &receiver.kind {
                        TExprKind::Local(local) if declared && is_adapter(name) => {
                            self.move_out(*local, span)?;
                            TExpr { ty: receiver.ty, span: receiver.span, kind: TExprKind::Local(*local) }
                        }
                        TExprKind::Read { place } if declared && is_adapter(name) && place.projections.is_empty() => {
                            self.move_out(place.local, span)?;
                            TExpr { ty: receiver.ty, span: receiver.span, kind: TExprKind::Move { place: place.clone() } }
                        }
                        _ => receiver.clone(),
                    };
                    let source = Source::Cursor { value: receiver, def, elem };
                    let item = self.item_of(&source, span)?;
                    Chain { source, item, steps: Vec::new(), prelude: Vec::new(), bound: None }
                }
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        self.apply_iter(name, chain, written, args, span, expected).map(Some)
    }

    /// `v.into_iter()` on a vector: `alloc::vec::IntoIter<T>`, the shipped type
    /// holding the vector the call takes by value.
    ///
    /// The position names the type when it writes `alloc::vec::IntoIter<T>`; a
    /// position that names nothing still gets rustc's answer, because
    /// `into_iter()` answers an `IntoIter` there too and the demand for one
    /// arrives at the *use* — `let mut rest = rest.into_iter();` then
    /// `self.state = Buffered { rest }`, which is anyhow's `chain.rs`. Answering
    /// the moved vector instead was a wrong type rather than a refusal: a `Vec`
    /// is not an `IntoIter`, so code stepping it through `next` was running
    /// against a container, and the `E0308` landed one statement later, about the
    /// field rather than the call.
    ///
    /// A position that names some *other* type keeps the lowering it had, which is
    /// the buffer the loop owns.
    ///
    /// A receiver that is a name is emptied (`move_out`); one that is an
    /// expression the call itself builds — `Vec::new()`, a `vec![…]`, a chain's
    /// answer — is nobody else's, so the walk takes the whole value without
    /// emptying anything. Every other shape has no binding to empty, exactly as
    /// the materialising path's `into_iter` says: the walk would free a buffer the
    /// field or the element still names.
    /// `o.into_iter()` where the position names `core::option::IntoIter<T>`: the
    /// declared walk holding the one option. `syn` writes the type as the `last`
    /// field of every punctuated iterator and steps it with `next`, counts it with
    /// `len` and clones it, so a position that names it gets the struct rather than
    /// the one-item vector the option otherwise materialises into.
    pub(crate) fn option_into_iter_value(&mut self, receiver: &TExpr, expected: Option<Ty>, span: Span) -> Result<Option<TExpr>, ()> {
        let Some(def) = self.res.builtins.option_into_iter else { return Ok(None) };
        let want = expected.map(|ty| self.representative(ty)).and_then(|ty| {
            let (template, args) = self.res.decompose(ty)?;
            (template == def && args.len() == 1).then(|| args[0])
        });
        let Some(want) = want else { return Ok(None) };
        let elem_ty = match self.representative(receiver.ty) {
            Ty::Option { elem } => elem.ty(self.store),
            Ty::OptRef { elem, mutable, raw } => Ty::optref_payload(elem, mutable, raw),
            _ => return Ok(None),
        };
        let want = self.representative(want);
        if elem_ty != want && self.unify(elem_ty, want).is_none() {
            return self.mismatch(span, want, elem_ty);
        }
        let Some(inst) = self.res.instantiate(&mut *self.store, def, &[elem_ty]) else {
            refusal(self.diags, span, "an `option::IntoIter` whose instantiation does not settle");
            return Err(());
        };
        Ok(Some(TExpr {
            ty: Ty::Adt(inst),
            span,
            kind: TExprKind::Struct { def, inst: vec![elem_ty], variant: None, fields: vec![receiver.clone()] },
        }))
    }

    /// `arr.into_iter()` where the position names `core::array::IntoIter<T, N>`:
    /// rustc's owned walk over an array, built as the two-field value it is — the
    /// array itself and the cursor at nought.
    fn array_into_iter_value(&mut self, receiver: TExpr, expected: Option<Ty>, span: Span) -> Result<Option<TExpr>, ()> {
        let Some(def) = self.res.builtins.array_into_iter else { return Ok(None) };
        let demanded = expected.map(|ty| self.representative(ty));
        let want = demanded.and_then(|ty| {
            let (template, args) = self.res.decompose(ty)?;
            (template == def && args.len() == 2).then(|| args)
        });
        if demanded.is_none() || want.is_none() {
            return Ok(None);
        }
        let (elem, len) = match self.representative(receiver.ty) {
            Ty::Array { elem, len } => (elem, Ty::Const(len)),
            Ty::ArrayParam { elem, param } => (elem, Ty::ConstParam(param)),
            _ => return Ok(None),
        };
        let elem_ty = elem.ty(self.store);
        if let Some(args) = want {
            let want_elem = self.representative(args[0]);
            if elem_ty != want_elem && self.unify(elem_ty, want_elem).is_none() {
                return self.mismatch(span, want_elem, elem_ty);
            }
        }
        let built = match &receiver.kind {
            TExprKind::Local(local) => {
                let local = *local;
                self.move_out(local, span)?;
                Some(TExpr { ty: receiver.ty, span, kind: TExprKind::Local(local) })
            }
            TExprKind::Read { place } if place.projections.is_empty() => {
                let local = place.local;
                self.move_out(local, span)?;
                Some(TExpr { ty: receiver.ty, span, kind: TExprKind::Local(local) })
            }
            TExprKind::Array { .. } | TExprKind::Block(_) | TExprKind::Call { .. } | TExprKind::MethodCall { .. } | TExprKind::CallValue { .. } | TExprKind::Move { .. } => Some(receiver.clone()),
            _ => None,
        };
        let Some(inner) = built else {
            if demanded.is_some() {
                refusal(
                    self.diags,
                    span,
                    "an `into_iter()` by value on an array that is not a name (a field of a place, or an element), which has no binding to empty",
                );
                return Err(());
            }
            return Ok(None);
        };
        let inst = vec![elem_ty, len];
        let Some(inst_def) = self.res.instantiate(&mut *self.store, def, &inst) else {
            refusal(
                self.diags,
                span,
                &format!("an owned walk over `{}` whose instantiation does not settle", self.shown(receiver.ty)),
            );
            return Err(());
        };
        let at = TExpr { ty: Ty::Int(IntTy::Usize), span, kind: TExprKind::Int(0) };
        Ok(Some(TExpr {
            ty: Ty::Adt(inst_def),
            span,
            kind: TExprKind::Struct { def, inst, variant: None, fields: vec![inner, at] },
        }))
    }

    fn vec_into_iter_value(&mut self, receiver: TExpr, expected: Option<Ty>, span: Span) -> Result<Option<TExpr>, ()> {
        let Some(def) = self.res.builtins.vec_into_iter else { return Ok(None) };
        let demanded = expected.map(|ty| self.representative(ty));
        let want = demanded.and_then(|ty| {
            let (template, args) = self.res.decompose(ty)?;
            (template == def && args.len() == 1).then(|| args[0])
        });
        let Ty::Vec { elem } = self.representative(receiver.ty) else { return Ok(None) };
        let elem_ty = elem.ty(self.store);
        if let Some(want) = want {
            let want = self.representative(want);
            if elem_ty != want && self.unify(elem_ty, want).is_none() {
                return self.mismatch(span, want, elem_ty);
            }
        } else if demanded.is_some() {
            return Ok(None);
        }
        let built = match &receiver.kind {
            TExprKind::Local(local) => {
                let local = *local;
                self.move_out(local, span)?;
                // The vector's *value*, not a read of its place: `TExprKind::Local` of a
                // moved binding is the whole-value transfer (`TExprKind::Read` copies the
                // three words and leaves the source's own release in place, which freed the
                // same buffer twice — measured as an abort after the right answer printed).
                Some(TExpr { ty: Ty::Vec { elem }, span, kind: TExprKind::Local(local) })
            }
            TExprKind::Read { place } if place.projections.is_empty() => {
                let local = place.local;
                self.move_out(local, span)?;
                Some(TExpr { ty: Ty::Vec { elem }, span, kind: TExprKind::Local(local) })
            }
            // A vector that is a *field* of a place — `self.inner.into_iter()` in a
            // method that takes `self` by value. A method's receiver is read without
            // moving it (the method is not chosen yet), so what arrives here is a
            // read of the field; the call's own receiver is by value, so the field is
            // the thing that moves. `take_fields_out` is the pair `let v = self.inner;`
            // lowers to — the read, then the cut that leaves the slot naming nothing,
            // with the parent's glue stepping over it — and it refuses the shapes
            // rustc refuses: a field behind a reference (`E0507`) and a field of a
            // type with a `Drop` (`E0509`).
            TExprKind::Read { place } if matches!(place.projections.first(), Some(TProjection::Field(_))) => {
                let written = self.place_field_text(place);
                Some(self.take_fields_out(&mut place.clone(), receiver.ty, &written, span)?)
            }
            // A vector this expression *builds* is nobody else's, so the walk takes
            // the value the expression answers with no binding to empty.
            TExprKind::VecLit { .. }
            | TExprKind::VecNew { .. }
            | TExprKind::VecFromSlice(_)
            | TExprKind::Block(_)
            | TExprKind::Call { .. }
            | TExprKind::MethodCall { .. }
            | TExprKind::CallValue { .. }
            | TExprKind::Move { .. } => Some(receiver.clone()),
            _ => None,
        };
        let Some(inner) = built else {
            // A shape with no binding of its own and no value of its own either:
            // refused by name where the position demanded the type (nothing else
            // can be answered without freeing a buffer a place still owns), and
            // left to the materialising path where it demanded nothing.
            if demanded.is_some() {
                refusal(
                    self.diags,
                    span,
                    "an `into_iter()` by value on a vector that is not a name (a field of a place, or an element), which has no binding to empty",
                );
                return Err(());
            }
            return Ok(None);
        };
        let Some(inst) = self.res.instantiate(&mut *self.store, def, &[elem_ty]) else {
            refusal(
                self.diags,
                span,
                &format!("an owned walk over `{}` whose instantiation does not settle", self.shown(receiver.ty)),
            );
            return Err(());
        };
        Ok(Some(TExpr {
            ty: Ty::Adt(inst),
            span,
            kind: TExprKind::Struct { def, inst: vec![elem_ty], variant: None, fields: vec![inner] },
        }))
    }

    /// Whether this expression is a chain rooted at a name whose type is a sequence.
    ///
    /// Read from the bindings' types only: nothing is evaluated and no diagnostic is
    /// reported here, so a chain that turns out not to be one costs nothing.
    fn chain_rooted(&self, expr: &ExprTree) -> bool {
        match &expr.kind {
            ExprKind::MethodCall(payload) => {
                let MethodCallExpr { receiver, name, .. } = &**payload;
match name.as_str() {
                "iter" | "into_iter" | "iter_mut" | "enumerate" | "windows" => self.sequence_root(receiver),
                "by_ref" => true,
                _ if is_adapter(name) || is_consumer(name) => self.chain_rooted(receiver),
                _ => false,
            }
            },
            _ => false,
        }
    }

    /// Whether a name's own type is a sequence — a slice, an array or a vector —
    /// or the expression is a sequence this build can read where it is written: an
    /// array literal or a `vec![…]`. The literals are named from the syntax alone,
    /// which is all this probe can see, and `chain_of` still decides what the
    /// expression is: one that is not a sequence answers `None` and the ordinary
    /// method surface takes the call. Without them `[1u8, 2, 3].iter().fold(…)`
    /// materialised its source into a vector first, which a chain over `&T` items
    /// cannot do soundly.
    fn sequence_root(&self, expr: &ExprTree) -> bool {
        if matches!(expr.kind, ExprKind::Array { .. } | ExprKind::VecLit { .. }) {
            return true;
        }
        // A call's answer — `self.unroll_args_in_group(&group.id).iter().map(..)` —
        // is the same shape as a literal here, and for the same reason: the
        // sequence it answers is a temporary, and a chain that *materialises* its
        // source into a vector first hands each item out of a buffer the block
        // that built it releases where it ends. A chain rooted here is one block,
        // so the temporary is declared in the block that walks it, and the walk
        // outlives neither. Whether the call really answers a sequence is
        // `chain_of`'s question: one that does not answers `None` and the ordinary
        // method surface takes the call.
        if matches!(expr.kind, ExprKind::Call(_) | ExprKind::MethodCall(_)) {
            return true;
        }
        let ExprKind::Path(payload) = &expr.kind else { return false };
        let segments = &payload.segments;
        if segments.len() != 1 {
            return false;
        }
        match self.lookup_local(&segments[0]) {
            Some(local) => matches!(
                self.representative(self.locals[local as usize].ty),
                Ty::Slice { .. } | Ty::Array { .. } | Ty::Vec { .. }
            ),
            None => false,
        }
    }

    /// A chain read from the syntax down. `None` when the receiver is not a chain
    /// this build reads as one — the caller's cue to try the ordinary surface.
    /// `expected` is the demand the call above this chain makes of the item it
    /// produces — a `collect::<Vec<T>>()`'s element type, say. It reaches the last
    /// adapter written, because that is the one whose answer the consumer reads;
    /// every adapter below it is checked with no demand, as rustc's inference has
    /// nothing to say about it either.
    fn chain_of(&mut self, prelude: &mut Vec<TStmt>, expr: &ExprTree, expected: Option<Ty>) -> Result<Option<Chain>, ()> {
        let ExprKind::MethodCall(payload) = &expr.kind else { return Ok(None) };
        let MethodCallExpr { receiver, name, name_span: span, args, .. } = &**payload;
        match name.as_str() {
            "iter" | "into_iter" | "iter_mut" => {
                self.iter_source_args(name, args, *span)?;
                let source = self.check_sequence(prelude, receiver, name == "into_iter", name == "iter_mut", *span)?;
                let Some(source) = source else { return Ok(None) };
                let item = self.item_of(&source, *span)?;
                Ok(Some(Chain { source, item, steps: Vec::new(), prelude: Vec::new(), bound: None }))
            }
            "windows" if args.len() == 1 => {
                let source = self.check_sequence(prelude, receiver, false, false, *span)?;
                let Some(Source::Slice { value, elem, .. }) = source else { return Ok(None) };
                let Some(base) = sequence_place(&value) else { return Ok(None) };
                let size = self.check_expr(&args[0], Some(usize_ty()))?;
                let size = self.coerce(*span, usize_ty(), size)?;
                let row = self.store.intern_pointee(Ty::Slice { elem, mutable: false, raw: false });
                let slice = ElemTy::Slice(row);
                let source = Source::Windows { base, elem, slice, size };
                Ok(Some(Chain { source, item: slice, steps: Vec::new(), prelude: Vec::new(), bound: None }))
            }
            // `it.by_ref()` walks the binding's own iterator state through a
            // mutable borrow, so the elements taken here are gone for the next
            // walk of the same binding.
            "by_ref" if args.is_empty() => {
                let (place, ty) = self.check_place(receiver)?;
                self.check_place_can_write(&place, receiver.span, false)?;
                let Some(elem) = self.declared_iterator_elem(ty, name, *span)? else { return Ok(None) };
                let Some((template, argv)) = self.res.decompose(self.representative(ty)) else { return Ok(None) };
                let Some(def) = self.res.instantiate(&mut *self.store, template, &argv) else { return Ok(None) };
                let value = TExpr {
                    ty: self.reference_of(ty, true),
                    span: *span,
                    kind: TExprKind::Borrow { place, mutable: true },
                };
                let source = Source::Cursor { value, def, elem };
                let item = self.item_of(&source, *span)?;
                Ok(Some(Chain { source, item, steps: Vec::new(), prelude: Vec::new(), bound: None }))
            }
            // A consumer ends a chain: `v.iter().count().map(..)` has an `usize`
            // where an iterator would have to be, so the call above it is checked
            // against what `count` answered, by the ordinary surface.
            _ if is_adapter(name) => {
                // A transparent adapter — `filter`, `take`, `skip`, `copied`, `rev` —
                // hands the same item on, so the consumer's demand keeps travelling
                // down to the `map` that makes it. One that makes a new item
                // (`map`, `enumerate`, `zip`) is where the demand stops: `map` is
                // the step it belongs to, and a pair is not what the consumer named.
                let below = match name.as_str() {
                    "map" | "enumerate" | "zip" => None,
                    _ => expected,
                };
                let Some(mut chain) = self.chain_of(prelude, receiver, below)? else { return Ok(None) };
                self.push_step(&mut chain, name, args, *span, expected)?;
                Ok(Some(chain))
            }
            _ => Ok(None),
        }
    }

    /// A sequence read as a value rather than as the root of a chain: a slice, an
    /// array or a vector, by its place when it has one and by a temporary when it is
    /// written in place. `mutable` is `iter_mut`'s mood: the walk hands `&mut T`,
    /// so the receiver has to be writable first.
    fn check_sequence(
        &mut self,
        prelude: &mut Vec<TStmt>,
        expr: &ExprTree,
        by_move: bool,
        mutable: bool,
        span: Span,
    ) -> Result<Option<Source>, ()> {
        if self.is_place(expr) {
            let (place, ty) = self.check_place(expr)?;
            if mutable {
                self.check_place_can_write(&place, expr.span, false)?;
            }
            let value = TExpr { ty, span: expr.span, kind: TExprKind::Read { place } };
            return self.sequence_source(prelude, value, by_move, mutable, span);
        }
        let value = self.check_expr(expr, None)?;
        self.sequence_source(prelude, value, by_move, mutable, span)
    }

    /// `set.iter()` over a `BTreeSet`: the set is walked in key order into a
    /// materialised vector of the references the chain hands on. A set is not a
    /// sequence this build indexes, so the same `ForBTreeSet` loop a `for` head
    /// uses is the walk; the vector is the chain's own source afterwards.
    fn btreeset_iter_chain(&mut self, receiver: TExpr, span: Span) -> Result<Option<Chain>, ()> {
        let mut prelude = Vec::new();
        let (place, def) = match &receiver.kind {
            TExprKind::Local(local) => match self.representative(receiver.ty) {
                Ty::Adt(def) => (TPlace { local: *local, projections: Vec::new() }, def),
                Ty::Ref { def, .. } => (TPlace { local: *local, projections: vec![TProjection::Deref] }, def),
                _ => return Ok(None),
            },
            TExprKind::Read { place } => match self.representative(receiver.ty) {
                Ty::Adt(def) => (place.clone(), def),
                Ty::Ref { def, .. } => {
                    let mut place = place.clone();
                    place.projections.push(TProjection::Deref);
                    (place, def)
                }
                _ => return Ok(None),
            },
            _ => match self.representative(receiver.ty) {
                Ty::Ref { def, .. } => {
                    let local = self.mint(receiver.ty, false, span);
                    prelude.push(TStmt::Let { local, init: Some(receiver.clone()) });
                    (TPlace { local, projections: vec![TProjection::Deref] }, def)
                }
                Ty::Adt(def) => {
                    let local = self.mint(receiver.ty, false, span);
                    prelude.push(TStmt::Let { local, init: Some(receiver.clone()) });
                    (TPlace { local, projections: Vec::new() }, def)
                }
                _ => return Ok(None),
            },
        };
        let Some((busty_store::BuiltinKind::BTreeSet, params)) = self.res.builtin_kind(def) else {
            return Ok(None);
        };
        let Some(&elem) = params.first() else { return Ok(None) };
        let var_ty = match self.representative(elem) {
            Ty::Str | Ty::String => Ty::Str,
            other => {
                let Some(elem) = ElemTy::of(self.store, other) else { return Ok(None) };
                self.borrow_of(elem, false)
            }
        };
        let inner = match ElemTy::of(self.store, var_ty) {
            Some(inner) => inner,
            None => return Ok(None),
        };
        let flat = self.mint(Ty::Vec { elem: inner }, true, span);
        prelude.push(TStmt::Let { local: flat, init: Some(vec_new(inner, span)) });
        let var = self.mint(var_ty, false, span);
        let push = TExpr {
            ty: Ty::Unit,
            span,
            kind: TExprKind::VecPush {
                base: TPlace { local: flat, projections: Vec::new() },
                value: Box::new(read(var, var_ty, span)),
            },
        };
        prelude.push(TStmt::Expr(TExpr {
            ty: Ty::Unit,
            span,
            kind: TExprKind::ForBTreeSet {
                label: None,
                var,
                set: Box::new(TExpr {
                    ty: Ty::Adt(def),
                    span,
                    kind: TExprKind::BTreeSetIter { set: place, set_ty: Ty::Adt(def) },
                }),
                body: TBlock { stmts: vec![TStmt::Expr(push)], tail: None, ty: Ty::Unit, diverges: false },
            },
        }));
        let source = Source::Vec { value: read(flat, Ty::Vec { elem: inner }, span), elem: inner };
        let item = self.item_of(&source, span)?;
        Ok(Some(Chain { source, item, steps: Vec::new(), prelude, bound: None }))
    }

    /// The source a checked value stands for: a slice read where it is, an array
    /// read through a made slice, a vector borrowed through one — or, for
    /// `into_iter` on a name, the vector itself, moved into the loop.
    fn sequence_source(
        &mut self,
        prelude: &mut Vec<TStmt>,
        value: TExpr,
        by_move: bool,
        mutable: bool,
        span: Span,
    ) -> Result<Option<Source>, ()> {
        // A sequence reached through a reference is borrowed even for `into_iter`:
        // `(&v).into_iter()` and `(&arr).into_iter()` hand `&T`, the same item their
        // `iter()` does, because the buffer is still the referent's. Only a sequence
        // this binding owns is taken apart.
        let through_a_reference = match &value.kind {
            TExprKind::Read { place } => place.projections.iter().any(|projection| matches!(projection, TProjection::Deref)),
            _ => false,
        };
        let by_move = by_move && !through_a_reference;
        match self.representative(value.ty) {
            Ty::Slice { elem, .. } => Ok(Some(Source::Slice { value, elem, borrowed: true, mutable })),
            Ty::Array { elem, len } => {
                // An array taken by value whose element owns a buffer is walked as
                // the `for` this build already has: the elements leave the array one
                // per turn, so a chain over it — the loop itself, a `collect`, the
                // Vec an `into_iter()` bound to a name materialises — owns each
                // element once. Reading them through a made slice copies the words
                // out while the array keeps them, and the array's own release then
                // frees a buffer its copy already freed.
                if by_move && self.owns_a_read_value(elem.ty(self.store)) {
                    let taken = match &value.kind {
                        // The array is moved out of the place it was read from, as
                        // `v.into_iter()` moves a vector: the walk takes the value,
                        // and a later use of the name is rustc's E0382.
                        TExprKind::Read { place } => {
                            if place.projections.is_empty() {
                                self.move_out(place.local, span)?;
                            }
                            TExpr { ty: value.ty, span, kind: TExprKind::Move { place: place.clone() } }
                        }
                        TExprKind::Local(local) => {
                            self.move_out(*local, span)?;
                            TExpr { ty: value.ty, span, kind: TExprKind::Move { place: place(*local) } }
                        }
                        // An array this expression built owns itself already.
                        _ => value,
                    };
                    return Ok(Some(Source::Array { value: taken, elem }));
                }
                let place = self.temp_place(prelude, value, span)?;
                Ok(Some(Source::Slice {
                    value: TExpr {
                        ty: Ty::Slice { elem, mutable, raw: false },
                        span,
                        kind: TExprKind::MakeSlice { place, mutable, elem, len },
                    },
                    elem,
                    borrowed: !by_move,
                    mutable,
                }))
            }
            Ty::Vec { elem } => self.vec_source(prelude, &value, elem, by_move, mutable, span).map(Some),
            _ => Ok(None),
        }
    }

    /// A `Range<T>` held in a binding as a chain's source: `let s = 1..5; s.sum()`.
    ///
    /// rustc's `Range<T>` is an `Iterator`, and this build already walks one
    /// written at the receiver (`(1..5).sum()`) and one in a `for`'s `in`
    /// position. In all three the value is the struct of two fields it is, so a
    /// binding is read from its own fields, by name and in the walk's order: a
    /// layout's order is not the source's. Reading the *place* rather than a copy
    /// of it is what makes the walk see the endpoints the binding actually holds,
    /// `let start = 1; let s = start..4;` included.
    ///
    /// Only a place answers. A range this expression builds is
    /// [`Self::range_chain_call`]'s, above, and one reached through a field or an
    /// element has no binding for a consumer to spend.
    fn range_value_source(&mut self, value: &TExpr, span: Span) -> Result<Option<Source>, ()> {
        let Some((def, args)) = self.res.decompose(self.representative(value.ty)) else { return Ok(None) };
        if args.len() != 1 || self.res.adt_name(def) != Some("Range") || !self.res.is_floor(self.res.module_of(def)) {
            return Ok(None);
        }
        let read = match &value.kind {
            TExprKind::Local(local) => place(*local),
            TExprKind::Read { place: read } if read.projections.is_empty() => read.clone(),
            _ => return Ok(None),
        };
        let fields = self
            .res
            .adt(def)
            .and_then(|adt| adt.variants.first())
            .map(|variant| variant.fields.clone())
            .unwrap_or_default();
        let index = |name: &str| fields.iter().position(|field| field.name.as_deref() == Some(name)).map(|at| at as u32);
        let (Some(start_field), Some(end_field)) = (index("start"), index("end")) else { return Ok(None) };
        let element = args[0];
        // A range walks only its own integer bounds — rustc's `Step` is what makes
        // `Range<f64>` refuse as an iterator — so the binding is held to the same
        // sentence the range written at a receiver is.
        if !matches!(self.representative(element), Ty::Int(_) | Ty::IntVar(_)) {
            refusal(self.diags, span, &format!("an iterator over a range of `{}`", self.shown(element)));
            return Err(());
        }
        let Some(elem) = ElemTy::of(self.store, self.representative(element)) else {
            refusal(self.diags, span, &format!("an iterator over a range of `{}`", self.shown(element)));
            return Err(());
        };
        let elem_ty = elem.ty(self.store);
        let field = |index: u32| TExpr {
            ty: elem_ty,
            span,
            kind: TExprKind::Read {
                place: TPlace { local: read.local, projections: [read.projections.clone(), vec![TProjection::Field(index)]].concat() },
            },
        };
        // rustc's `Range` is not `Copy`, and every `Iterator` call takes `self` by
        // value: the binding is spent, so a second use is rustc's E0382 rather
        // than a second walk over endpoints the first call already answered.
        self.move_out(read.local, span)?;
        Ok(Some(Source::Range { start: field(start_field), end: field(end_field), inclusive: false, elem }))
    }

    /// `<I as IntoIterator>::IntoIter` for a bare parameter whose declaration binds
    /// `IntoIterator`, or `None` for every other receiver.
    ///
    /// Gated on the **type**, never on `open_param`: `Checker::open` is false inside
    /// a method's open check by construction (`open` requires `self_ty.is_none()`),
    /// and every body this exists for — `proc_macro2`'s `TokenStream::extend`,
    /// `TokenStream::from_iter` — is a method.
    fn param_into_iter_projection(&mut self, receiver: &TExpr) -> Result<Option<TExpr>, ()> {
        let Ty::Param(index) = self.representative(receiver.ty) else { return Ok(None) };
        let Some(param) = self.res.params(self.param_owner).get(index as usize).cloned() else { return Ok(None) };
        let Some(into_iterator) = self.res.prelude_trait_def(&mut *self.store, "IntoIterator") else { return Ok(None) };
        let declares = self.res.param_bounds(&param).into_iter().any(|(bound, _)| bound == into_iterator);
        if !declares {
            return Ok(None);
        }
        // `into_iter` takes its receiver by value: the call spends the binding it
        // names, exactly as a by-value method receiver does.
        if let TExprKind::Local(local) = &receiver.kind {
            self.move_out(*local, receiver.span)?;
        }
        let ty = self.res.projection_applied(&mut *self.store, receiver.ty, into_iterator, "IntoIter", None);
        Ok(Some(TExpr { ty, span: receiver.span, kind: receiver.kind.clone() }))
    }

    /// Whether `ty` is one of rustc's iterators, which is what its blanket
    /// `impl<I: Iterator> IntoIterator for I` makes an `IntoIterator`: the same
    /// question, asked of the same rows, that a written `I: IntoIterator` bound is
    /// answered by. A type with an `IntoIterator` impl of its own is *that* impl's
    /// answer and must not be taken here — `for x in b` over a crate's own
    /// `IntoIterator` walks `b.into_iter()`, not `b`.
    fn answers_into_iter(&self, receiver: &TExpr) -> bool {
        // A parameter's own declaration decides this call: `I: IntoIterator`
        // does not promise `I: Iterator`, so `it.into_iter()` is the bound's
        // method and the associated `IntoIter` is what the walk steps. Asked of
        // the impl rows instead, an unbounded generic impl answers "possibly"
        // for any open subject — `impl<T> Iterator for Once<T>` made `I:
        // Iterator` read true, and the call was answered with `I` itself.
        if matches!(receiver.ty, Ty::Param(_)) {
            return false;
        }
        let Some(def) = self.res.traits.iter().find(|decl| decl.name == "Iterator").map(|decl| decl.def) else {
            return false;
        };
        self.res.implements(&self.store, receiver.ty, def)
    }

    /// The place a counted handle's value lives at — `(*rc)` — when the receiver
    /// is one and names storage of its own. The handle keeps its pointer in a
    /// field (at the layout's index, which is not always nought), so the place is
    /// that field and then the read through it. A handle this expression *builds*
    /// (`Rc::new(vec![…]).iter()`) has no place: the view would borrow a value
    /// whose only owner dies with the statement, which is why rustc refuses the
    /// same shape at a `for` head.
    ///
    /// Every layer between the receiver and the sequence is peeled: a written
    /// reference (`&Rc<Vec<T>>`, which names the handle), a `Box` (whose level is
    /// the read alone, and whose `[T]` is a `BoxSlice` rather than a `Box`), and
    /// the standard library's counted pointers. `Rc<Box<Vec<T>>>` is a handle
    /// around a box, and the walk is `(**self.inner)`, so the levels compose
    /// exactly as the box steps of the method lookup do.
    fn behind_smart_pointer(&self, value: &TExpr) -> Option<(TPlace, Ty)> {
        let mut place = match &value.kind {
            TExprKind::Local(local) => place(*local),
            TExprKind::Read { place } => place.clone(),
            _ => return None,
        };
        let mut ty = self.representative(value.ty);
        // A receiver that already *is* the sequence answers nothing here: the
        // caller's own dispatch is the one that reads it, and naming the same
        // place back would be the recursion this door exists to feed.
        let mut peeled = 0usize;
        for _ in 0..3 {
            match ty {
                Ty::Slice { .. } | Ty::Vec { .. } | Ty::Array { .. } if peeled > 0 => return Some((place, ty)),
                Ty::Slice { .. } | Ty::Vec { .. } | Ty::Array { .. } => return None,
                // A boxed slice is its pair of words behind the box, so its level
                // is the read and the sequence is the slice those words name.
                Ty::BoxSlice { elem } => {
                    place.projections.push(TProjection::Deref);
                    peeled += 1;
                    return Some((place, Ty::Slice { elem, mutable: false, raw: false }));
                }
                _ => {}
            }
            if let Some(pointee) = self.reference_pointee(ty) {
                place.projections.push(TProjection::Deref);
                peeled += 1;
                ty = self.representative(pointee);
                continue;
            }
            if let Ty::Box(id) = ty {
                ty = self.representative(self.store.pointee_of(id)?);
                place.projections.push(TProjection::Deref);
                peeled += 1;
                continue;
            }
            let (word, target) = self.smart_pointer_word(ty)?;
            let (def, _) = self.decompose(ty)?;
            let slot = self.layout_index(def, 0, word)?;
            place.projections.push(TProjection::Field(slot));
            place.projections.push(TProjection::Deref);
            peeled += 1;
            ty = self.representative(target);
        }
        None
    }

    /// A vector as a source: borrowed through a slice, so a chain never takes the
    /// vector away from the name it was written on — or, for `into_iter` on a name,
    /// moved into the loop that owns its buffer. `mutable` is `iter_mut`'s mood, and
    /// it types the view the walk reads (`&mut [T]`).
    fn vec_source(
        &mut self,
        prelude: &mut Vec<TStmt>,
        value: &TExpr,
        elem: ElemTy,
        by_move: bool,
        mutable: bool,
        span: Span,
    ) -> Result<Source, ()> {
        if by_move {
            let local = match &value.kind {
                TExprKind::Local(local) => {
                    self.move_out(*local, span)?;
                    *local
                }
                TExprKind::Read { place } if place.projections.is_empty() => {
                    self.move_out(place.local, span)?;
                    place.local
                }
                // A field of a binding this body owns — `self.inner` inside
                // `fn into_iter(self)` — is taken out as `base.field` used by value
                // is: a move that cuts the slot, then the loop's own local owns the
                // buffer. The restrictions are that path's (not behind a reference,
                // no `Drop` on the parent, nothing still borrowing the place).
                TExprKind::Read { place } if !place.projections.is_empty() => {
                    let mut place = place.clone();
                    let written = self.locals[place.local as usize].name.clone();
                    let value = self.take_fields_out(&mut place, Ty::Vec { elem }, &written, span)?;
                    let local = self.mint(Ty::Vec { elem }, false, span);
                    prelude.push(TStmt::Let { local, init: Some(value) });
                    self.locals[local as usize].moved = true;
                    local
                }
                // A vector this expression *builds* — `vec![1, 2, 3].into_iter()`,
                // `Vec::new()`, a call's answer, the vector a chain above
                // materialised — is promoted to a local of the loop's own, exactly
                // as `temp_place` promotes the temporary of a borrowed sequence.
                // Nothing else names that local, so the loop takes the buffer rather
                // than a second owner of it: the same handover `move_out` makes for
                // a binding, without a binding to empty.
                TExprKind::VecLit { .. }
                | TExprKind::VecNew { .. }
                | TExprKind::VecFromSlice(_)
                | TExprKind::Block(_)
                | TExprKind::Call { .. }
                | TExprKind::MethodCall { .. }
                | TExprKind::CallValue { .. }
                | TExprKind::OptionUnwrap { .. }
                | TExprKind::OptionIntoIter { .. }
                | TExprKind::VecDrain { .. }
                | TExprKind::VecChain { .. }
                | TExprKind::Move { .. } => {
                    let local = self.mint(Ty::Vec { elem }, false, span);
                    prelude.push(TStmt::Let { local, init: Some(value.clone()) });
                    self.locals[local as usize].moved = true;
                    local
                }
                // Everything else reads the vector out of a place that still names
                // the buffer — a field, an element, an address — so the loop would
                // free what that place still owns.
                _ => {
                    refusal(
                        self.diags,
                        span,
                        "an `into_iter()` by value on a vector that is not a name (a field, an element or an address this build cannot empty), which has no binding to empty",
                    );
                    return Err(());
                }
            };
            return Ok(Source::Vec { value: read(local, Ty::Vec { elem }, span), elem });
        }
        let place = self.temp_place(prelude, value.clone(), span)?;
        Ok(Source::Slice {
            value: TExpr {
                ty: Ty::Slice { elem, mutable, raw: false },
                span,
                kind: TExprKind::MakeSlice { place, mutable, elem, len: 0 },
            },
            elem,
            borrowed: true,
            mutable,
        })
    }

    /// The place a value is read from: its own when it is a place, and a temporary
    /// holding it otherwise. A temporary is declared where it is minted, so the
    /// block that declares the chain's names has to be the one that is being built.
    ///
    /// A field read **through a pointer** is the place it names, not a temporary of
    /// its own: `self.groups.iter().find(..).expect(..).args.iter()` — clap's
    /// `command.rs:5059` — is a sequence owned by the pointee, and copying the
    /// vector out of the reference would make this block's temporary a second owner
    /// of a buffer the pointee still frees. Only the pointer's own value is
    /// declared here (a reference owns nothing), and the place projects the
    /// dereference and the field through it.
    fn temp_place(&mut self, prelude: &mut Vec<TStmt>, value: TExpr, span: Span) -> Result<TPlace, ()> {
        match &value.kind {
            TExprKind::Read { place } => Ok(place.clone()),
            TExprKind::Local(local) => Ok(place(*local)),
            TExprKind::FieldMove { base, deref: true, index } | TExprKind::ReadField { base, deref: true, index } => {
                let mut place = match &base.kind {
                    TExprKind::Read { place } => place.clone(),
                    TExprKind::Local(local) => place(*local),
                    _ => {
                        let local = self.mint(base.ty, false, span);
                        prelude.push(TStmt::Let { local, init: Some((**base).clone()) });
                        place(local)
                    }
                };
                place.projections.push(TProjection::Deref);
                place.projections.push(TProjection::Field(*index));
                Ok(place)
            }
            _ => {
                let local = self.mint(value.ty, false, span);
                prelude.push(TStmt::Let { local, init: Some(value) });
                Ok(place(local))
            }
        }
    }

    /// The item a source hands a chain.
    ///
    /// A borrowed sequence whose element owns a buffer hands `&T` — rustc's own
    /// answer — because a value read out of it would be a second owner of the
    /// buffer the sequence still names: `v.iter()` over a `Vec<OsString>` cannot
    /// give a closure an `OsString`. That item is [`ElemTy::Ref`], the address of
    /// the slot, read in place. Every other element keeps this build's value model
    /// (see this module's note), so a chain over numbers and plain structs is
    /// unchanged, and `into_iter()` over a vector owns its buffer and hands the
    /// value itself.
    /// The item a shipped text iterator answers, when `def` is one of them:
    /// `Bytes` yields the byte, `Chars` the scalar, `CharIndices` the pair of the
    /// scalar's byte offset and the scalar, and both `escape_debug`s yield the
    /// scalar of the escape they walk. `None` is a type that is not one of
    /// these, which is how every other `Adt` receiver keeps whatever method
    /// lookup was going to say about it.
    fn text_iterator_elem(&mut self, def: DefId) -> Option<ElemTy> {
        let builtins = &self.res.builtins;
        if builtins.bytes == Some(def) {
            Some(ElemTy::Int(IntTy::U8))
        } else if builtins.chars == Some(def)
            || builtins.str_escape_debug == Some(def)
            || builtins.char_escape_debug == Some(def)
        {
            Some(ElemTy::Char)
        } else if builtins.char_indices == Some(def) {
            Some(ElemTy::Tuple(self.store.intern_tuple(&[Ty::Int(IntTy::Usize), Ty::Char])))
        } else if self
            .store
            .prelude
            .is_some_and(|prelude| prelude.split == def || prelude.split_by == def || prelude.lines == def)
        {
            // `text.split(c)`'s own `next` answers `Option<&str>`, so a chain over
            // one — `s.split(',').collect::<Vec<&str>>()`, `.count()`, `.map(..)` —
            // walks the segments its cursor hands out.
            Some(ElemTy::Str)
        } else {
            None
        }
    }

    /// `it.chain(other)` on a value whose type is a shipped iterator: rustc's
    /// adapter, and no method any impl table here declares — `slice::Iter` a
    /// signature can name, `Chars`, a crate's own `Iterator`. Without this the
    /// call fell through to `E0599 no method named \`chain\` found for struct
    /// \`Iter\``, which is a method rustc answers (`slice::Iter::chain` is the
    /// trait's, not the type's). A `Vec`'s own `chain` is the surface below's, and
    /// a sequence that is not an iterator has no `chain` in rustc either.
    fn chain_over_a_shipped_walk(&self, name: &str, receiver: &TExpr) -> bool {
        name == "chain" && matches!(self.representative(receiver.ty), Ty::Adt(_) | Ty::App(_))
    }

    /// The item a shipped sequence walk named as a type answers: `slice::Iter<T>`
    /// hands the address of the slot it reads (`&T`, exactly what a chain over
    /// `v.iter()` carries), and `alloc::vec::IntoIter<T>` hands the element itself,
    /// because the walk owns the buffer. `None` for every other type, which is how
    /// a receiver that names something else keeps the method lookup it had.
    fn named_walk_elem(&mut self, ty: Ty) -> Option<ElemTy> {
        let (template, args) = self.res.decompose(self.representative(ty))?;
        let arg = *args.first()?;
        if self.res.builtins.slice_iter == Some(template) {
            let element = ElemTy::of(self.store, arg)?;
            let reference = reference_to(self.store, element, false);
            return ElemTy::of(self.store, reference);
        }
        if self.res.builtins.vec_into_iter == Some(template) {
            return ElemTy::of(self.store, arg);
        }
        None
    }

    /// Whether the type has an `Iterator` impl of its own — the one question
    /// `collect` asks of its receiver: a value that already is an iterator is
    /// answered by its `Item`, never by the collection the call builds.
    pub(crate) fn is_declared_iterator(&mut self, ty: Ty) -> bool {
        let Some(iterator) = self.iterator_trait() else { return false };
        matches!(ty, Ty::Adt(_) | Ty::App(_)) && self.res.impl_method(ty, iterator, "next").is_some()
    }

    /// The item a **crate's own** `impl Iterator` binds, when the type has one:
    /// the head a chain over that value walks. rustc resolves `skip`, `take`,
    /// `map` and the rest of the adaptors on any `Iterator` through the trait's
    /// provided methods, and this build's surface has no `Skip<I>` to hand back —
    /// so the value is a chain source and the adapter materialises, exactly as
    /// `v.iter().skip(1)` already does over a sequence. anyhow's
    /// `Error::chain().skip(1)` is the shape (`src/fmt.rs:12`).
    ///
    /// `None` when the type has no such impl, when the name is a method the type
    /// declares itself — an inherent `map` is the program's, not an adapter's,
    /// and this arm runs before the ordinary lookup — or when the item is not a
    /// shape the chain's slot can carry. The last case leaves the call to the
    /// ordinary trait-method lookup, where the trait's provided method (such as
    /// `Iterator::any` over `Result<char, &OsStr>`) can still answer it.
    fn declared_iterator_elem(&mut self, ty: Ty, name: &str, span: Span) -> Result<Option<ElemTy>, ()> {
        // `rev` is not this path's. `rev_call`, below the adapter surface, builds
        // the `Rev<I>` value whose walk is the iterator's own `next_back` — the
        // order a set is reversed in — where a materialised forward walk would
        // print the elements in the sequence's order and claim the sequence was
        // reversed (`corpus/expr/iter_user_rev_back`).
        if name == "rev" {
            return Ok(None);
        }
        let Some(iterator) = self.iterator_trait() else { return Ok(None) };
        if self.res.impl_method(ty, iterator, "next").is_none() {
            // A dependency's generic `Iterator` impl may have its `next` row
            // withheld when the body cannot be carried, but the impl still tells
            // the checker the associated `Item`. Keep the ordinary builtins out
            // of this fallback: if they have no `Item` binding here their own
            // method lookup already answers `next`.
            let subject = self.projection(ty);
            if !self.res.implements(self.store, ty, iterator)
                || self.res.assoc_unique(&mut *self.store, subject, iterator, "Item").is_none()
            {
                return Ok(None);
            }
        }
        if self.res.candidates(ty, name).iter().any(|method| method.trait_def.is_none()) {
            return Ok(None);
        }
        let subject = self.projection(ty);
        if !self.self_settled(subject) {
            return Ok(None);
        }
        let Some(item) = self.res.assoc_unique(&mut *self.store, subject, iterator, "Item") else {
            return Ok(None);
        };
        match ElemTy::of(self.store, item) {
            Some(elem) => Ok(Some(elem)),
            None => Ok(None),
        }
    }

    fn item_of(&mut self, source: &Source, span: Span) -> Result<ElemTy, ()> {
        let elem = source.elem();
        // A borrowed sequence hands `&T` — rustc's item for `iter()` — whatever the
        // element is: `needle.iter().enumerate()` is `(usize, &u8)`, so a closure
        // written `|b: &u8|` and a head written `for (i, &b)` are the shapes the
        // program has, and a value handed where rustc hands a reference is a
        // program this build compiles into a copy rustc binds as an address.
        //
        // `into_iter()` over a vector owns its buffer and hands the value itself.
        //
        // An element that is *already* a reference is addressed as well, because
        // `slice::Iter<'a, T>`'s item is `&'a T` for every `T`: `words.iter()` over
        // a `Vec<&str>` is `&&str`, and the item is one layer over the source's
        // element rather than the element's own type. Handing the element itself
        // dropped that layer, so a `Vec<(usize, &&str)>` and a `copied()` over a
        // `&&str` item were both refused on a program rustc compiles.
        let borrowed = matches!(source, Source::Slice { borrowed: true, .. });
        if !borrowed {
            return Ok(elem);
        }
        // `v.iter_mut()`'s item is `&mut T` where `v.iter()`'s is `&T`: the loop
        // hands the element's own address in both, and the mood is what tells the
        // checker whether a write through it reaches the sequence. The reference is
        // interned as the element's `Ty`, so the row `ElemTy::RefTo` names carries
        // the flag and `ty()` reads it back (`Ty::Ref` and `Ty::PrimRef` carry it
        // inline).
        let mutable = matches!(source, Source::Slice { mutable: true, .. });
        let reference = reference_to(self.store, elem, mutable);
        match ElemTy::of(self.store, reference) {
            Some(item) => Ok(item),
            None => {
                refusal(
                    self.diags,
                    span,
                    &format!("an iterator chain over `{}` elements (a reference to one has no element here)", self.shown(elem.ty(self.store))),
                );
                Err(())
            }
        }
    }

    /// One adapter, checked against the item type the chain hands it.
    fn push_step(&mut self, chain: &mut Chain, name: &str, args: &[ExprTree], span: Span, expected: Option<Ty>) -> Result<(), ()> {
        let item = chain.elem().ty(self.store);
        if name == "enumerate" {
            if !args.is_empty() {
                self.diags.error(Code::WRONG_ARG_COUNT, span, "this method takes 0 arguments");
                return Err(());
            }
            let tuple = self.store.intern_tuple(&[usize_ty(), item]);
            chain.steps.push(Step::Enumerate { tuple });
            return Ok(());
        }
        if name == "rev" {
            if !args.is_empty() {
                self.diags.error(Code::WRONG_ARG_COUNT, span, "this method takes 0 arguments");
                return Err(());
            }
            chain.steps.push(Step::Rev);
            return Ok(());
        }
        if name == "fuse" {
            if !args.is_empty() {
                self.diags.error(Code::WRONG_ARG_COUNT, span, "this method takes 0 arguments");
                return Err(());
            }
            chain.steps.push(Step::Fuse);
            return Ok(());
        }
        // `peekable()` is the identity here, and it is not a `Step`: rustc's
        // adaptor wraps the walk in a one-item cache so the item can be read
        // without being taken, and this build's sequence is the materialised walk
        // itself — every element is still in it until `next` takes one off the
        // front, so `peek` reads where `next` would take. A step that did nothing
        // would also be a step `chain.steps.is_empty()` no longer sees, and that
        // emptiness is what lets `next`/`peek` step a *binding* in place.
        if name == "peekable" {
            if !args.is_empty() {
                self.diags.error(Code::WRONG_ARG_COUNT, span, "this method takes 0 arguments");
                return Err(());
            }
            return Ok(());
        }
        if name == "flatten" {
            if !args.is_empty() {
                self.diags.error(Code::WRONG_ARG_COUNT, span, "this method takes 0 arguments");
                return Err(());
            }
            // An item that is a type with its own `IntoIterator` impl (a wrapper
            // around a sequence, `proc_macro2::TokenStream`) flattens through its
            // `into_iter()`: each answer is collected and extended in, the same
            // loop `flat_map` lowers.
            if let Some(to) = self.flatten_iter_item(chain.elem())? {
                let item = chain.elem();
                let item_name = "<the flattened item>";
                let at = |name: &str| ExprTree {
                    span,
                    kind: ExprKind::Path(Box::new(PathExpr { segments: vec![name.to_owned()], span, type_args: Vec::new(), qualifier_type_args: Vec::new() })),
                };
                let iter_call = ExprTree {
                    span,
                    kind: ExprKind::MethodCall(Box::new(MethodCallExpr {
                        receiver: Box::new(at(item_name)),
                        name: "into_iter".to_owned(),
                        name_span: span,
                        type_args: Vec::new(),
                        args: Vec::new(),
                    })),
                };
                let collect_call = ExprTree {
                    span,
                    kind: ExprKind::MethodCall(Box::new(MethodCallExpr {
                        receiver: Box::new(iter_call),
                        name: "collect".to_owned(),
                        name_span: span,
                        type_args: Vec::new(),
                        args: Vec::new(),
                    })),
                };
                let closure = ExprTree {
                    span,
                    kind: ExprKind::Closure(Box::new(ClosureExpr {
                        params: vec![ClosureParamTree {
                            pattern: PatTree::Binding { name: item_name.to_owned(), mutable: false, by_ref: None, span },
                            ty: None,
                            span,
                        }],
                        body: Box::new(collect_call),
                        by_move: false,
                        ret: None,
                    })),
                };
                let item_ty = item.ty(self.store);
                let want = FnSig { unsafety: false, params: vec![item_ty], ret: Ty::Vec { elem: to } };
                let (f, _) = self.iter_closure(&closure, &want, Some(Ty::Vec { elem: to }), span)?;
                chain.steps.push(Step::FlatMap { f, inner: to });
                return Ok(());
            }
            let to = self.flatten_item(chain.elem(), span)?;
            chain.steps.push(Step::Flatten { to });
            return Ok(());
        }
        if name == "cloned" || name == "copied" {
            if !args.is_empty() {
                self.diags.error(Code::WRONG_ARG_COUNT, span, "this method takes 0 arguments");
                return Err(());
            }
            // rustc's `cloned`/`copied` turn `&T` into `T`: the step reads the
            // value behind the item, which is what the chain carries next. An item
            // that is not a reference is `expected `&_, found `T`` there, and a
            // no-op here would compile a program rustc refuses.
            let Some(behind) = chain.elem().pointee(self.store) else {
                self.diags.error(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    span,
                    format!(
                        "the trait bound `{}: Copy` is not satisfied: a `{name}` takes the item by reference, and this item is `{}`",
                        self.shown(item),
                        self.shown(item)
                    ),
                );
                return Err(());
            };
            // A pointee that owns its storage cannot be *copied* out of an element
            // the sequence still owns: the copy's header is a second owner of one
            // buffer, which is a release too many.
            if self.copy_is_a_second_owner(behind.ty(self.store), 0) {
                if name == "copied" {
                    // rustc's `copied` requires `T: Copy`, and a type that owns a
                    // buffer is not one.
                    self.diags.error(
                        Code::TRAIT_NOT_IMPLEMENTED,
                        span,
                        format!("the trait bound `{}: Copy` is not satisfied", self.shown(behind.ty(self.store))),
                    );
                    return Err(());
                }
                // `cloned` on such an item is the item's own `Clone` — rustc's
                // `cloned` is `map(|x| x.clone())`, and for a `String` or a struct
                // holding one that is the deep copy, not the byte copy the item
                // read would make. Answered by the same step `map` builds, so the
                // `Clone` asked here is the one an `x.clone()` written at the site
                // would ask, and a pointee with no reachable `Clone` refuses with
                // `map`'s own sentence.
                let item_name = "<the item this cloned clones>";
                let name_tree = |name: &str| ExprTree {
                    span,
                    kind: ExprKind::Path(Box::new(PathExpr { segments: vec![name.to_owned()], span, type_args: Vec::new(), qualifier_type_args: Vec::new() })),
                };
                let cloned = ExprTree {
                    span,
                    kind: ExprKind::Closure(Box::new(ClosureExpr {
                        params: vec![ClosureParamTree {
                            pattern: PatTree::Binding { name: item_name.to_owned(), mutable: false, by_ref: None, span },
                            ty: None,
                            span,
                        }],
                        body: Box::new(ExprTree {
                            span,
                            kind: ExprKind::MethodCall(Box::new(MethodCallExpr {
                                receiver: Box::new(name_tree(item_name)),
                                name: "clone".to_owned(),
                                name_span: span,
                                type_args: Vec::new(),
                                args: Vec::new(),
                            })),
                        }),
                        by_move: false,
                        ret: None,
                    })),
                };
                let want = FnSig { unsafety: false, params: vec![item], ret: self.fresh_generic(span) };
                let (f, ret) = self.iter_closure(&cloned, &want, None, span)?;
                let Some(to) = ElemTy::of(self.store, self.representative(ret)) else {
                    refusal(
                        self.diags,
                        span,
                        &format!("a `cloned` that answers `{}`, which a chain cannot hold (an element here is a number, a `bool`, a `char`, a struct or a `String`)", self.shown(ret)),
                    );
                    return Err(());
                };
                chain.steps.push(Step::Map { f, to, by_ref: None });
                return Ok(());
            }
            chain.steps.push(Step::Copied { to: behind, cloned: name == "cloned" });
            return Ok(());
        }
        if args.len() != 1 {
            self.diags.error(
                Code::WRONG_ARG_COUNT,
                span,
                format!("this method takes 1 argument but {} were supplied", args.len()),
            );
            return Err(());
        }
        match name {
            // `flat_map(f)`: `f` answers a sequence for each item and the chain
            // walks its elements — rustc's `map` then `flatten`. An item here is a
            // value, not a cursor, so each sequence the closure answers is
            // materialised where it is called and the rest of the chain walks the
            // vector they were extended into; `run` is where that boundary sits.
            "flat_map" => {
                let want = FnSig { unsafety: false, params: vec![item], ret: self.fresh_generic(span) };
                let (f, ret) = self.iter_closure(&args[0], &want, None, span)?;
                let Some(inner) = self.sequence_elem(ret) else {
                    refusal(
                        self.diags,
                        span,
                        &format!("a `flat_map` whose closure answers `{}`, which is not a sequence (this build walks the vector a chain materialises)", self.shown(ret)),
                    );
                    return Err(());
                };
                chain.steps.push(Step::FlatMap { f, inner });
                Ok(())
            }
            "map" => {
                // `v.iter().map(|x| x.into()).collect::<Vec<T>>()`: the only thing
                // that says what `into` converts to is the collection, so the
                // consumer's element type is *offered* to the body as an
                // expectation. Offered, not imposed: a body that answers something
                // else (`|x| &x`) keeps its own type, because `Vec<T>` built from
                // `&T` is rustc's E0277 and `chain_block` reads that off the
                // *answered* type. So a hinted check that fails is taken back and
                // the closure is checked again with no expectation at all, which is
                // the shape that goes on to produce that refusal.
                let hint = self.collected_element(expected);
                let converted;
                let arg = if is_conversion_method(&args[0]) {
                    converted = conversion_closure(span);
                    &converted
                } else {
                    &args[0]
                };
                let mut checked = None;
                if let Some(hint) = hint {
                    let mark = self.diags.checkpoint();
                    let locals = self.locals.len();
                    let want = FnSig { unsafety: false, params: vec![item], ret: self.fresh_generic(span) };
                    match self.iter_closure(arg, &want, Some(hint), span) {
                        Ok(pair) => checked = Some(pair),
                        Err(()) => {
                            self.diags.rewind(mark);
                            self.locals.truncate(locals);
                        }
                    }
                }
                let (f, ret) = match checked {
                    Some(pair) => pair,
                    None => {
                        let want = FnSig { unsafety: false, params: vec![item], ret: self.fresh_generic(span) };
                        self.iter_closure(arg, &want, None, span)?
                    }
                };
                // A closure answering a reference (`|p| &p.x`) hands this build the
                // pointee by value — the same reading every chain has here (values,
                // not `&T`) — and the answer is remembered: `impl Sum<&i64> for i64`
                // makes that chain legal in rustc, so the chain itself is not the
                // place to refuse it. A `collect` that names the value's own type
                // is (`Vec<i64>` from `&i64` items, rustc's E0277).
                let answered = self.representative(ret);
                // Over an item the chain hands as a *borrow* (`v.iter()`), the
                // reference the closure answers is the item the chain hands on:
                // rustc's `Map<Iter<'_, T>, _>` has `Item = &U`, and
                // `collect::<Vec<&U>>()` and `impl Iterator<Item = &U>` both name
                // exactly that. Answering the pointee by value instead laid down
                // `Vec<U>` where the position demanded `Vec<&U>` — `E0277 the
                // associated type `Item` does not match` on
                // `self.keys.iter().map(|x| &x.key)`.
                if item.is_reference() && matches!(answered, Ty::Ref { .. } | Ty::PrimRef { .. } | Ty::AppRef { .. } | Ty::RefTo { .. }) {
                    let Some(elem) = ElemTy::of(self.store, answered) else {
                        refusal(
                            self.diags,
                            span,
                            &format!(
                                "a `map` to `{}`: the item of a chain is held in a vector, whose element is a number, a `bool`, a `char` or a struct",
                                self.shown(ret)
                            ),
                        );
                        return Err(());
                    };
                    chain.steps.push(Step::Map { f, to: elem, by_ref: None });
                    return Ok(());
                }
                let by_ref = match answered {
                    Ty::Ref { .. } | Ty::PrimRef { .. } | Ty::AppRef { .. } | Ty::RefTo { .. } => Some(answered),
                    _ => None,
                };
                // A reference to a value that owns its buffer is the item itself,
                // not a value copied through it: `v.iter().map(|s| s.as_os_str())`
                // answers `&OsStr`, and dereferencing that into an owned `OsStr`
                // would be a second owner of text the sequence still names. It is
                // the element `ElemTy::Ref` spells, which is the type a `collect`
                // into `Vec<&OsStr>` lays down.
                if let Some(Ty::Ref { def, mutable }) = by_ref {
                    chain.steps.push(Step::Map { f, to: ElemTy::Ref { def, mutable }, by_ref: None });
                    return Ok(());
                }
                let to = match by_ref {
                    Some(Ty::Ref { def, .. }) => ElemTy::Adt(def),
                    Some(Ty::AppRef { app, .. }) => match ElemTy::of(self.store, Ty::App(app)) {
                        Some(elem) => elem,
                        None => {
                            refusal(self.diags, span, "a `map` whose closure answers a reference to an instantiated type");
                            return Err(());
                        }
                    },
                    Some(Ty::PrimRef { elem, .. }) => elem,
                    Some(Ty::RefTo { .. }) | None => match ElemTy::of(self.store, answered).or_else(|| {
                        let (def, args) = self.res.decompose(answered)?;
                        self.res.instantiate(self.store, def, &args).map(ElemTy::Adt)
                    }) {
                        Some(elem) => elem,
                        None => {
                            refusal(
                                self.diags,
                                span,
                                &format!(
                                    "a `map` to `{}`: the item of a chain is held in a vector, whose element is a number, a `bool`, a `char` or a struct",
                                    self.shown(ret)
                                ),
                            );
                            return Err(());
                        }
                    },
                    Some(_) => unreachable!("by_ref is a reference"),
                };
                chain.steps.push(Step::Map { f, to, by_ref });
                Ok(())
            }
            "filter_map" => {
                // rustc: `filter_map<B, F>(self, f: F) where F: FnMut(Self::Item)
                // -> Option<B>`. The item reaches the closure by value, exactly as
                // `map`'s does, and what the chain hands on is the `Some` payload —
                // a `None` drops the item, so the sequence is shorter than its
                // source. That is the one thing this step does that `map` does not,
                // and it is why it cannot be lowered as `filter` and `map` over the
                // same closure: two calls per item would run the closure twice.
                let payload = self.fresh_generic(span);
                let option_ret = match payload {
                    Ty::GenVar(index) => Ty::Option { elem: ElemTy::GenVar(index) },
                    _ => payload,
                };
                let want = FnSig { unsafety: false, params: vec![item], ret: option_ret };
                let (f, ret) = self.iter_closure(&args[0], &want, None, span)?;
                let ret = self.settled(ret);
                // What the chain hands on is `B`, the payload of the closure's
                // answer — the reading `find_map`'s terminal asks for too, so it is
                // `option_item`'s to answer. The refusal it owes is the step's: this
                // one's item becomes an element of the vector the walk builds.
                let to = match self.option_item(ret) {
                    Some(Ok(elem)) => elem,
                    Some(Err(())) => {
                        refusal(
                            self.diags,
                            span,
                            &format!(
                                "a `filter_map` whose closure answers `{}`: the item of a chain is held in a vector, whose element is a number, a `bool`, a `char` or a struct",
                                self.shown(ret)
                            ),
                        );
                        return Err(());
                    }
                    None => {
                        refusal(
                            self.diags,
                            span,
                            &format!(
                                "a `filter_map` whose closure answers `{}`: rustc's `filter_map` takes an `Option`, and a `None` is the item this step drops",
                                self.shown(ret)
                            ),
                        );
                        return Err(());
                    }
                };
                chain.steps.push(Step::FilterMap { f, to });
                Ok(())
            }
            "filter" => {
                // `filter` hands its predicate the item through a borrow — rustc's
                // `filter<P: FnMut(&Self::Item) -> bool>` — so an unannotated
                // `|c| *c != ' '` is a `&char` and the dereference is ordinary code.
                // Declaring the item itself made that deref an `E0614` on a `char`
                // the closure never received. `find`, a few arms down, declares the
                // same thing.
                //
                // An item that is *already* an address takes one more layer, as
                // rustc declares `&&Item`: `|x| **x % 2 == 1` over an `iter()`'s
                // `&i32` is the same two dereferences it is under rustc. That holds
                // for an address the chain carries as a *value* in a slot — a
                // scalar's, which is `Ty::PrimRef`.
                //
                // An address of an aggregate is the element's own storage (#815),
                // and there is no slot holding that address for a `&&Item` to point
                // at: declaring one hands the predicate the address as though it
                // were the value, and `filter(|a| a.required)` then keeps nothing
                // where rustc keeps one. That shape keeps the declaration it has
                // until the chain lowers a second layer for itself.
                let item = chain.elem();
                let item_ty = item.ty(self.store);
                let param = reference_to(self.store, item, false);
                let want = FnSig { unsafety: false, params: vec![param], ret: Ty::Bool };
                let (f, _) = self.iter_closure(&args[0], &want, None, span)?;
                chain.steps.push(Step::Filter { f });
                Ok(())
            }
            "skip_while" => {
                let item = chain.elem();
                let param = reference_to(self.store, item, false);
                let want = FnSig { unsafety: false, params: vec![param], ret: Ty::Bool };
                let (f, _) = self.iter_closure(&args[0], &want, None, span)?;
                chain.steps.push(Step::SkipWhile { f });
                Ok(())
            }
            "take" | "skip" => {
                let n = self.check_expr(&args[0], Some(usize_ty()))?;
                let n = self.coerce(span, usize_ty(), n)?;
                chain.steps.push(match name {
                    "take" => Step::Take(n),
                    _ => Step::Skip(n),
                });
                Ok(())
            }
            "zip" => {
                let (vec, elem, second) = self.collect_operand(&args[0], span)?;
                // The pair is built by reading the second vector by index, which
                // releases nothing: an element that owns its buffer would be
                // copied out of a slot it still owns. rustc's `zip` pairs by
                // reference for the same reason, and the item here is a value.
                if self.copy_is_a_second_owner(elem.ty(self.store), 0) {
                    refusal(
                        self.diags,
                        span,
                        &format!(
                            "a `zip` whose right side owns something (`{}`): this build pairs items by value",
                            self.shown(elem.ty(self.store))
                        ),
                    );
                    return Err(());
                }
                let tuple = self.store.intern_tuple(&[item, elem.ty(self.store)]);
                chain.steps.push(Step::Zip { vec, elem, tuple, second });
                Ok(())
            }
            _ => unreachable!("push_step takes an adapter only"),
        }
    }

    /// The second sequence of a `zip`, collected into a vector: a chain read from
    /// the syntax down (`b.iter().map(f)`), or a sequence value (`b`), which
    /// rustc's `zip` takes through `IntoIterator`. The third answer is the type
    /// rustc names for that sequence as an iterator, when this file can spell it.
    fn collect_operand(&mut self, expr: &ExprTree, span: Span) -> Result<(TExpr, ElemTy, Option<String>), ()> {
        let mut prelude = Vec::new();
        let chain = match self.chain_of(&mut prelude, expr, None)? {
            Some(mut chain) => {
                chain.prelude = prelude;
                chain
            }
            None => {
                // Three other sequences reach a `zip`: a range written where the
                // second side is wanted (`…zip(1..=6)`), an iterator value
                // (`…zip(s.chars())`, a `slice::Iter` a name holds), and a
                // sequence value, which rustc takes through `IntoIterator` — by
                // value, so a vector written here moves rather than being read
                // through a borrow it would hand `&T` from.
                if let Some(source) = self.range_source(expr, span)? {
                    let item = self.item_of(&source, span)?;
                    return self.zip_with(Chain { source, item, steps: Vec::new(), prelude: Vec::new(), bound: None }, span, item);
                }
                let value = if self.is_place(expr) {
                    // A name is read as its place, not moved by the argument read:
                    // the sequence below decides whether this `zip` takes the
                    // buffer over (`move_out`) or borrows it.
                    let (place, ty) = self.check_place(expr)?;
                    TExpr { ty, span: expr.span, kind: TExprKind::Read { place } }
                } else {
                    self.check_expr(expr, None)?
                };
                let mut own = Vec::new();
                let source = match self.cursor_source(&value, span)? {
                    Some(source) => Some(source),
                    None => self.sequence_source(&mut own, value, true, false, span)?,
                };
                match source {
                    Some(source) => {
                        let item = self.item_of(&source, span)?;
                        Chain { source, item, steps: Vec::new(), prelude: own, bound: None }
                    }
                    None => {
                        refusal(self.diags, span, "a `zip` of something that is not a sequence");
                        return Err(());
                    }
                }
            }
        };
        let elem = chain.elem();
        self.zip_with(chain, span, elem)
    }

    /// The pair a `zip` builds from a checked second sequence: the sequence
    /// materialised, and the name rustc gives it.
    fn zip_with(&mut self, chain: Chain, span: Span, elem: ElemTy) -> Result<(TExpr, ElemTy, Option<String>), ()> {
        // A sequence value reaches `zip` through `IntoIterator`, which is the
        // `into_iter` spelling for every source this file has.
        let second = self.chain_iterator_type(&chain);
        let vec = self.chain_block(chain, Ask::Collect, span, Some(Ty::Vec { elem }))?;
        Ok((vec, elem, second))
    }

    /// An iterator *value* as a source: `s.chars()` and the two walks a program
    /// can name as types hand the items their own `next()` answers, exactly as
    /// the receiver of an adapter over a bound iterator does — and so does a type
    /// the crate wrote an `impl Iterator` for, which is the same rule
    /// [`Checker::declared_iterator_elem`] answers for that receiver. `csv`
    /// writes `self.iter().zip(other.iter())` over its own two record walks, and
    /// the right-hand side of a `zip` reaches the sequence model here.
    fn cursor_source(&mut self, value: &TExpr, span: Span) -> Result<Option<Source>, ()> {
        let Ty::Adt(def) = self.representative(value.ty) else { return Ok(None) };
        let elem = match self.text_iterator_elem(def) {
            Some(elem) => Some(elem),
            None => match self.named_walk_elem(value.ty) {
                Some(elem) => Some(elem),
                None => self.declared_iterator_elem(value.ty, "zip", span)?,
            },
        };
        Ok(elem.map(|elem| Source::Cursor { value: value.clone(), def, elem }))
    }

    /// A range written as a value — `1..=6` — as a source: the bounds checked
    /// exactly as a `for` over the same range checks them.
    fn range_source(&mut self, expr: &ExprTree, span: Span) -> Result<Option<Source>, ()> {
        let ExprKind::Range { start, end, inclusive } = &expr.kind else { return Ok(None) };
        let (Some(start), Some(end)) = (start, end) else {
            refusal(self.diags, span, "an iterator over a range with no start or no end");
            return Err(());
        };
        let start = self.check_expr(start, None)?;
        let end = self.check_expr(end, Some(self.representative(start.ty)))?;
        let var_ty = self.representative(start.ty);
        if !matches!(var_ty, Ty::Int(_) | Ty::IntVar(_)) {
            refusal(self.diags, span, &format!("an iterator over a range of `{}`", self.shown(var_ty)));
            return Err(());
        }
        let Some(elem) = ElemTy::of(self.store, var_ty) else {
            refusal(self.diags, span, &format!("an iterator over a range of `{}`", self.shown(var_ty)));
            return Err(());
        };
        let end = self.coerce(span, start.ty, end)?;
        Ok(Some(Source::Range { start, end, inclusive: *inclusive, elem }))
    }

    /// The inner sequence a `flatten` reads, as `(the row holding its Ty::Vec,
    /// borrowed)`: an owned inner sequence — `vec::IntoIter<Vec<T>>` — is
    /// [`ElemTy::Vec`]'s own row and hands its elements by value, and a borrowed one
    /// — `slice::Iter<Vec<T>>`'s `&Vec<T>` — is the container row behind the
    /// reference and hands `&T`, which is rustc's `Flatten<Iter<Vec<T>>>` item.
    fn flatten_inner(&mut self, item: ElemTy) -> Option<(u32, bool)> {
        match item {
            ElemTy::Vec(row) => Some((row, false)),
            ElemTy::RefTo(_) => match item.pointee(self.store) {
                Some(ElemTy::Vec(row)) => Some((row, true)),
                _ => None,
            },
            _ => None,
        }
    }

    /// The item a `flatten` hands on when the item before it is a type with its
    /// own `IntoIterator` (a struct holding a sequence): its `Item` binding is
    /// what the flattened walk yields. `None` for anything without one, which
    /// leaves the caller's own refusal standing.
    fn flatten_iter_item(&mut self, item: ElemTy) -> Result<Option<ElemTy>, ()> {
        let ty = self.representative(item.ty(self.store));
        if !matches!(ty, Ty::Adt(_) | Ty::App(_)) {
            return Ok(None);
        }
        let Some(inner) = self.declared_item_of(ty) else { return Ok(None) };
        Ok(ElemTy::of(self.store, inner))
    }

    /// The item a `flatten` hands on, from the item the step before it carries.
    fn flatten_item(&mut self, item: ElemTy, span: Span) -> Result<ElemTy, ()> {
        let Some((row, borrowed)) = self.flatten_inner(item) else {
            refusal(
                self.diags,
                span,
                &format!(
                    "a `flatten` whose item is not a sequence (`{}`): this build's flatten reads a `Vec` of `Vec`s, or the borrowed `&Vec` a slice walk hands",
                    self.shown(item.ty(self.store))
                ),
            );
            return Err(());
        };
        let Some(Ty::Vec { elem }) = self.store.pointee_of(row) else {
            refusal(self.diags, span, "a `flatten` whose inner sequence did not settle");
            return Err(());
        };
        if !borrowed {
            return Ok(elem);
        }
        let reference = reference_to(self.store, elem, false);
        match ElemTy::of(self.store, reference) {
            Some(to) => Ok(to),
            None => {
                refusal(
                    self.diags,
                    span,
                    &format!("a borrowed `flatten` over `{}` elements (a reference to one has no element here)", self.shown(elem.ty(self.store))),
                );
                Err(())
            }
        }
    }

    /// A closure — or a name, a function item or a function pointer — checked
    /// against the signature the chain calls it with. The item type is what the
    /// closure's parameter is: without it `|x| x * 2` would have nothing to infer
    /// from, which is why rustc's `Map` carries the same signature.
    fn iter_closure(&mut self, arg: &ExprTree, want: &FnSig, hint: Option<Ty>, span: Span) -> Result<(TExpr, Ty), ()> {
        if let ExprKind::Closure(payload) = &arg.kind {
            let ClosureExpr { params, body, by_move, ret } = &**payload;
            if params.len() != want.params.len() {
                let (takes, wants) = (params.len(), want.params.len());
                self.diags.error(
                    Code::CLOSURE_WRONG_PARAMS,
                    arg.span,
                    format!(
                        "closure is expected to take {wants} argument{}, but it takes {takes} argument{}",
                        if wants == 1 { "" } else { "s" },
                        if takes == 1 { "" } else { "s" },
                    ),
                );
                return Err(());
            }
            // A hinted answer is what the body is checked against; the closure's
            // own answer is still the step's item type, so a body that answers
            // something else is read from `have.ret` below rather than refused here.
            let asked_sig = match hint {
                Some(hint) => FnSig { unsafety: want.unsafety, params: want.params.clone(), ret: hint },
                None => want.clone(),
            };
            let closure = self.check_closure(arg.span, params, body, *by_move, ret, Some(&asked_sig))?;
            self.apply_call_hint(closure.ty, want);
            let Some(id) = closure_id(self.representative(closure.ty)) else {
                self.diags.error(Code::TYPE_MISMATCH, span, "mismatched types: this closure is not one of this build's");
                return Err(());
            };
            let have = match self.store.closures.get(id as usize) {
                Some(row) => row.sig.clone(),
                None => return Err(()),
            };
            // The closure's own answer is the step's item type; a `filter` asks for
            // `bool` and a body that answers anything else is rustc's E0308.
            let ret = self.settle(have.ret, span)?;
            let asked = self.settle(want.ret, span)?;
            if asked != ret && hint.is_none() {
                return self.mismatch(span, asked, ret);
            }
            return Ok((closure, ret));
        }
        // A name, a function item or a function pointer: its own signature is what
        // the call is checked against. A generic function named here is one
        // instantiation — the step's own signature says which, exactly as a
        // parameter's `Fn(..)` bound does at a call.
        let saved_hint = self.fn_item_hint.take();
        let asked_sig = match hint {
            Some(hint) => FnSig { unsafety: want.unsafety, params: want.params.clone(), ret: hint },
            None => want.clone(),
        };
        if self.names_generic_fn(arg) {
            self.fn_item_hint = Some(asked_sig);
        }
        let value = self.check_expr(arg, None);
        self.fn_item_hint = saved_hint;
        let value = value?;
        let Some(sig) = self.callable_sig(value.ty) else {
            self.diags.error(
                Code::NOT_CALLABLE,
                span,
                format!("expected a closure, found `{}`", self.shown(value.ty)),
            );
            return Err(());
        };
        let mut value = value;
        if let Ty::RefTo { pointee, .. } = self.representative(value.ty) {
            if let Some(inner) = self.store.pointee_of(pointee).map(|inner| self.representative(inner)) {
                if matches!(inner, Ty::Closure(_) | Ty::FnPtr(_) | Ty::FnItem(_)) {
                    value = TExpr { ty: inner, span: value.span, kind: TExprKind::Deref(Box::new(value)) };
                }
            }
        }
        if sig.params.len() != want.params.len() {
            self.diags.error(
                Code::WRONG_ARG_COUNT,
                span,
                format!("this function takes {} argument but {} were supplied", sig.params.len(), want.params.len()),
            );
            return Err(());
        }
        for (found, wanted) in sig.params.iter().zip(want.params.iter()) {
            if self.unify(*found, *wanted).is_none() {
                self.mismatch(span, *wanted, *found)?;
                return Err(());
            }
        }
        if self.unify(sig.ret, want.ret).is_none() {
            self.mismatch(span, want.ret, sig.ret)?;
            return Err(());
        }
        let ret = self.settle(sig.ret, span)?;
        let asked = self.settle(want.ret, span)?;
        if asked != ret {
            return self.mismatch(span, asked, ret);
        }
        Ok((value, ret))
    }

    /// The signature a value is called with, when it is something callable.
    pub(crate) fn callable_sig(&self, ty: Ty) -> Option<FnSig> {
        match self.representative(ty) {
            Ty::Closure(id) => self.store.closures.get(id as usize).map(|row| row.sig.clone()),
            Ty::FnPtr(id) => self.store.fn_ptrs.get(id as usize).cloned(),
            Ty::FnItem(def) => self.res.sig(def).cloned(),
            Ty::RefTo { pointee, .. } => self.store.pointee_of(pointee).and_then(|inner| self.callable_sig(inner)),
            Ty::PrimRef { elem, .. } => self.callable_sig(elem.ty(self.store)),
            _ => None,
        }
    }

    /// An element with every inference variable settled: what the loops' locals and
    /// the vectors between them are typed by. rustc's fallback (`i32`, `f64`) is
    /// what an element nothing constrained becomes.
    pub(crate) fn settle_elem(&mut self, elem: ElemTy) -> ElemTy {
        if !elem.is_open() {
            return elem;
        }
        match ElemTy::of(self.store, self.representative(elem.ty(self.store))) {
            Some(settled) if !settled.is_open() => settled,
            _ => match elem {
                ElemTy::FloatVar(_) => ElemTy::Float(FloatTy::F64),
                _ => ElemTy::Int(IntTy::I32),
            },
        }
    }

    /// The option a consumer answers with, and the element it carries: `&T` items
    /// answer `Option<&T>`, which this build spells as the niche'd [`Ty::OptRef`]
    /// — the same type a slice's `get` returns and a `Option<&T>` binding has, so
    /// `let last: Option<&i64> = v.iter().last()` names the answer it gets.
    fn some_of(&mut self, value: TExpr, item: ElemTy, span: Span) -> TExpr {
        let (option, _) = self.option_of(item);
        TExpr { ty: option, span, kind: TExprKind::Some(Box::new(value)) }
    }

    fn option_of(&mut self, item: ElemTy) -> (Ty, ElemTy) {
        match item.pointee(self.store) {
            Some(behind) => {
                // `iter_mut`'s item is `&mut T`, and the payload of `find`'s or
                // `next`'s answer is that reference itself. The mood is read off
                // the item's own type — the row a `RefTo` element names holds it,
                // and `Ref` carries it inline — so a write through the payload
                // reaches the sequence. Without it the answer was `Option<&T>` over
                // a `&mut T` item, and `if let Some(p) = v.iter_mut().find(..)` then
                // refused the write rustc accepts (`Vec::get_mut`'s answer is the
                // same `OptRef` one mood over).
                let mutable = busty_store::reference_layer(item.ty(self.store), &self.store.pointees).is_some_and(|layer| layer.mutable);
                (Ty::OptRef { elem: behind, mutable, raw: false }, behind)
            }
            None => (Ty::Option { elem: item }, item),
        }
    }

    /// The element the `Some` of an option a closure answered carries — `B` in
    /// `Option<B>`. It is the one question `filter_map`'s step and `find_map`'s
    /// terminal both ask of a closure's answer, so it is asked in one place.
    ///
    /// `None` says the answer is not an option at all, and `Some(Err(()))` says the
    /// payload is not an element this build can hold; each caller refuses in its
    /// own words, because what a `None` means is the step's or the terminal's.
    fn option_item(&mut self, answer: Ty) -> Option<Result<ElemTy, ()>> {
        match self.representative(answer) {
            // An owned payload is the element a `Ty::Option` carries; a reference
            // payload — `Option<&char>` from `|(c, v)| if *v { Some(c) } else {
            // None }` over an `iter()`'s `&(char, bool)` — is the niche'd
            // `Ty::OptRef`, and there the payload *is* the reference the closure
            // answered. Reading it as the pointee by value would lay down
            // `Vec<char>` where the position names `Vec<&char>`, and the word is a
            // reference, not a tag with one beside it.
            Ty::Option { elem } => Some(Ok(elem)),
            Ty::OptRef { elem, mutable, raw } => Some(ElemTy::of(self.store, Ty::optref_payload(elem, mutable, raw)).ok_or(())),
            _ => None,
        }
    }

    /// The value behind a chain's item: the item itself when it is a value, and
    /// the pointee when the source handed a reference — `sum`, a `copied` and an
    /// accumulator all work on the value, never on the address of one.
    fn behind(&mut self, item: ElemTy) -> ElemTy {
        item.pointee(self.store).unwrap_or(item)
    }

    /// A value with every reference layer between it and what it holds read
    /// through, and the type that leaves: `&&u32` reads to a `u32`, which is the
    /// value an ordering compares.
    fn behind_references(&self, mut value: TExpr, ty: Ty) -> (TExpr, Ty) {
        let mut ty = ty;
        while let Some(layer) = busty_store::reference_layer(ty, &self.store.pointees) {
            if layer.ty == ty {
                break;
            }
            value = TExpr { ty: layer.ty, span: value.span, kind: TExprKind::Deref(Box::new(value)) };
            ty = layer.ty;
        }
        (value, ty)
    }

    /// The collection a `collect::<T>()` names, as the type the chain must
    /// build. One written argument, as rustc's `collect` declares (`B:
    /// FromIterator<Self::Item>`); a written `_` or a name with one inside
    /// (`Vec<_>`) demands nothing and leaves the position to settle the item.
    ///
    /// A name this build cannot write down is left to `ty_of`, which refuses it
    /// by its own spelling — the same answer a written argument gets anywhere.
    pub(crate) fn written_collect_target(&mut self, written: &[TySrc], span: Span) -> Result<Option<Ty>, ()> {
        let [one] = written else {
            if written.len() > 1 {
                self.diags.error(
                    Code::GENERIC_ARGS,
                    span,
                    format!("method takes 1 generic argument but {} generic arguments were supplied", written.len()),
                );
                return Err(());
            }
            return Ok(None);
        };
        match self.ty_of(one, span) {
            Some(ty) => Ok(Some(ty)),
            None => Err(()),
        }
    }

    /// The element type a consumer asks the chain for, when it names a collection:
    /// `collect::<Vec<T>>()` written or inferred as `Vec<T>`. Nothing else is read
    /// as a demand — a `sum` into an integer is `chain_block`'s own case.
    fn collected_element(&mut self, expected: Option<Ty>) -> Option<Ty> {
        match expected.map(|ty| self.representative(ty)) {
            Some(Ty::Vec { elem }) => Some(elem.ty(self.store)),
            _ => None,
        }
    }

    /// A value type settled the way an item is: what `fold`'s accumulator is typed
    /// by when the closure above it did not name one.
    fn settled_value(&mut self, ty: Ty) -> Ty {
        match ElemTy::of(self.store, self.representative(ty)) {
            Some(elem) => self.settle_elem(elem).ty(self.store),
            None => self.representative(ty),
        }
    }

    /// A call's answer type, once inference has had its say: a literal variable
    /// falls back as rustc's does, and a generic argument nothing determined is
    /// E0282 — the closure was written with no way to know what it returns.
    fn settle(&mut self, ty: Ty, span: Span) -> Result<Ty, ()> {        match self.representative(ty) {
            Ty::GenVar(_) => {
                self.diags.error(
                    Code::TYPE_ANNOTATION_NEEDED,
                    span,
                    "type annotations needed: this closure's return type is not determined by its body",
                );
                Err(())
            }
            other => Ok(other),
        }
    }

    /// A position that writes a collection where an iterator stands is rustc's
    /// `E0308`: every source call and every adapter answers an iterator, and rustc
    /// never gathers one implicitly. The chain built here *is* the `Vec` this build
    /// materialises it into, so nothing later in the coercion can tell the two
    /// apart — this call site is the one place that knows the expression is an
    /// iterator, and `let v: Vec<String> = a.into_iter();` was compiling into an
    /// implicit `collect()` that rustc refuses. The same holds above an adapter:
    /// the found type is the outermost adapter's, which is why the answer is the
    /// chain's own spelling rather than the source's. Only a `Vec` is refused:
    /// every other demand already reaches the collection checks in `chain_block`.
    fn refuse_collection_demand_on_chain(
        &mut self,
        chain: &Chain,
        expected: Option<Ty>,
        span: Span,
    ) -> Result<(), ()> {
        // Two positions hand a chain a collection without demanding one: the
        // receiver of `collect`, which this build checks with the type the call
        // builds so the item settles (rustc's receiver there is the iterator), and
        // the value of an assignment into a binding that holds a chain's own
        // materialisation — that binding's type is the `Vec` this build built for
        // the chain, so the demand came from here and not from the program. Which
        // bindings those are is `Checker::materialised_locals`'s answer: a binding
        // over a `vec![…]` or a written annotation holds a real `Vec` and the rule
        // keeps it.
        if self.collect_receiver || self.assign_place {
            return Ok(());
        }
        let Some(want) = expected else { return Ok(()) };
        // A position that named an *adaptor* (`Map<…>`, `Cloned<…>`, `Flatten<…>`)
        // is not asking for a collection: it is asking for the very iterator the
        // chain answered, which this build holds as the sequence that iterator
        // produces. The written type is the only place the two demands differ, so
        // it is read before the representative — a `Vec` demand still refuses.
        if matches!(want, Ty::ChainSeq { .. }) {
            return Ok(());
        }
        if !matches!(self.representative(want), Ty::Vec { .. }) {
            return Ok(());
        }
        let Some(found) = self.chain_iterator_type(chain) else { return Ok(()) };
        let message = format!("mismatched types: expected `{}`, found `{}`", self.shown(want), found);
        self.diags.error(Code::TYPE_MISMATCH, span, message);
        Err(())
    }

    /// The type rustc answers for the iterator a call names, as its own label
    /// writes it: the source's iterator with each adapter of the chain wrapped
    /// around it in the order written. A borrow of a sequence is `Iter<'_, T>`, an
    /// array by value `IntoIter<T, N>`, a vector by value `IntoIter<T>`, a range
    /// `Range<T>`, a text walk `Bytes<'_>`/`Chars<'_>`/`CharIndices<'_>` and, over
    /// them, `Map<…, {closure@...}>`, `Filter<…, {closure@…}>`, `Rev<…>` and their
    /// kin. `None` when some part is not a type this build can spell, which leaves
    /// the position to the ordinary coercion rather than naming a type in a guess.
    fn chain_iterator_type(&self, chain: &Chain) -> Option<String> {
        let mut spelled = self.source_iterator_type(chain)?;
        for step in &chain.steps {
            spelled = match step {
                // rustc's own short label keeps the closure's shape and drops its
                // location, which is the only part of the name a reader needs.
                Step::Map { .. } => format!("Map<{spelled}, {{closure@...}}>"),
                Step::Filter { .. } => format!("Filter<{spelled}, {{closure@...}}>"),
                Step::SkipWhile { .. } => format!("SkipWhile<{spelled}, {{closure@...}}>"),
                Step::FilterMap { .. } => format!("FilterMap<{spelled}, {{closure@...}}>"),
                Step::Take(_) => format!("Take<{spelled}>"),
                Step::Skip(_) => format!("Skip<{spelled}>"),
                Step::Enumerate { .. } => format!("Enumerate<{spelled}>"),
                Step::Zip { second, .. } => format!("Zip<{spelled}, {}>", second.as_deref()?),
                Step::FlatMap { .. } => format!("FlatMap<{spelled}, {{closure@...}}>"),
                Step::Copied { cloned: true, .. } => format!("Cloned<{spelled}>"),
                Step::Copied { cloned: false, .. } => format!("Copied<{spelled}>"),
                Step::Flatten { .. } => format!("Flatten<{spelled}>"),
                Step::Rev => format!("Rev<{spelled}>"),
                Step::Fuse => format!("Fuse<{spelled}>"),
            };
        }
        Some(spelled)
    }

    /// The element of the sequence a `flat_map` closure answered: the vector a
    /// chain materialises, or a slice or array a program holds. `None` for
    /// anything else, which the step refuses by name.
    fn sequence_elem(&mut self, ty: Ty) -> Option<ElemTy> {
        match self.representative(ty) {
            Ty::Vec { elem } | Ty::Slice { elem, .. } | Ty::Array { elem, .. } => Some(elem),
            Ty::Ref { def, .. } => {
                let Some((busty_store::BuiltinKind::BTreeSet, params)) = self.res.builtin_kind(def) else {
                    return None;
                };
                let elem = *params.first()?;
                let var_ty = match self.representative(elem) {
                    Ty::Str | Ty::String => Ty::Str,
                    other => {
                        let elem = ElemTy::of(self.store, other)?;
                        self.borrow_of(elem, false)
                    }
                };
                ElemTy::of(self.store, var_ty)
            }
            _ => None,
        }
    }

    /// The type rustc answers for the iterator a source call makes, without the
    /// adapters over it — see [`Self::chain_iterator_type`], which is the name a
    /// demand on a whole chain answers with.
    fn source_iterator_type(&self, chain: &Chain) -> Option<String> {
        let elem_text = |elem: ElemTy| self.ty_text(elem.ty(self.store));
        let builtins = &self.res.builtins;
        match &chain.source {
            // `iter_mut`'s walk is rustc's `IterMut<'_, T>` — the same source one
            // mood over, which is what a demand on the chain has to be told apart
            // from `Iter<'_, T>` by.
            Source::Slice { elem, borrowed: true, mutable: false, .. } => Some(format!("Iter<'_, {}>", elem_text(*elem))),
            Source::Slice { elem, borrowed: true, mutable: true, .. } => Some(format!("IterMut<'_, {}>", elem_text(*elem))),
            Source::Slice { value, elem, borrowed: false, .. } => match &value.kind {
                TExprKind::MakeSlice { len, .. } => Some(format!("IntoIter<{}, {}>", elem_text(*elem), len)),
                _ => None,
            },
            Source::Array { value, elem } => match self.representative(value.ty) {
                Ty::Array { len, .. } => Some(format!("IntoIter<{}, {}>", elem_text(*elem), len)),
                _ => None,
            },
            Source::Vec { elem, .. } => Some(format!("IntoIter<{}>", elem_text(*elem))),
            Source::Range { elem, .. } => Some(format!("Range<{}>", elem_text(*elem))),
            // An iterator value does not say which sequence it came from, so the
            // name is read off the type it is. `slice::Iter<T>` hands `&T` and
            // `alloc::vec::IntoIter<T>` hands `T`, exactly as the item they carry
            // does.
            // A projection names no iterator type this build can write down: the
            // type it is is the source's `IntoIter`, which the image has no
            // spelling for. A demand on the chain is answered by the ordinary path.
            Source::Projection { .. } => None,
            Source::Windows { elem, .. } => Some(format!("Windows<'_, {}>", elem_text(*elem))),
            Source::Cursor { def, elem, .. } => match *def {
                def if builtins.bytes == Some(def) => Some("Bytes<'_>".to_owned()),
                def if builtins.chars == Some(def) => Some("Chars<'_>".to_owned()),
                def if builtins.char_indices == Some(def) => Some("CharIndices<'_>".to_owned()),
                def if builtins.str_escape_debug == Some(def) => Some("EscapeDebug<'_>".to_owned()),
                def if builtins.char_escape_debug == Some(def) => Some("EscapeDebug".to_owned()),
                def if builtins.slice_iter == Some(def) => {
                    let behind = elem.pointee(self.store)?;
                    Some(format!("Iter<'_, {}>", elem_text(behind)))
                }
                def if builtins.vec_into_iter == Some(def) => Some(format!("IntoIter<{}>", elem_text(*elem))),
                _ => None,
            },
        }
    }

    /// What an iterator call means: an adapter or a source hands back the sequence
    /// it made, and a consumer hands back what it read from it.
    fn apply_iter(
        &mut self,
        name: &str,
        mut chain: Chain,
        written: &[TySrc],
        args: &[ExprTree],
        span: Span,
        expected: Option<Ty>,
    ) -> Result<TExpr, ()> {
        let elem = chain.elem().ty(self.store);
        // `it.chain(other)` hands one walk's items and then the other's. This
        // build's chain is a sequence, not a cursor, so the two walks are gathered
        // where the adapter is written and the answer is the concatenation the two
        // vectors' own `chain` already builds — the `VecChain` `a.chain(b)` lowers
        // to, whose elements move into the new buffer and whose two halves are
        // released without element glue.
        if name == "chain" && args.len() == 1 && written.is_empty() {
            let mixed = Ty::Vec { elem: chain.elem() };
            let gathered = self.chain_block(chain, Ask::Collect, span, Some(mixed))?;
            // The argument is whatever `IntoIterator` rustc accepts beside a walk
            // over this item: a vector already, or a walk this build gathers the
            // same way. Read with no demand so the second side keeps its own
            // answer, then gathered at the collection this step's item names.
            let other = self.check_expr(&args[0], None)?;
            let Ty::Vec { elem: held } = mixed else { unreachable!("a chain gathers into a vector") };
            let second = match self.representative(other.ty) {
                // An `Option` is rustc's `IntoIterator` of nought or one, and the
                // vector it materialises into is the answer — the same rule the
                // vector's own `chain` surface applies to the same argument.
                Ty::Option { elem: payload } if payload == held => TExpr {
                    ty: Ty::Vec { elem: held },
                    span: other.span,
                    kind: TExprKind::OptionIntoIter { option: Box::new(other) },
                },
                _ => match self.iter_value_call(other.clone(), "collect", &[], &[], span, Some(mixed))? {
                    Some(collected) => collected,
                    None => self.coerce(span, mixed, other)?,
                },
            };
            if self.representative(second.ty) != self.representative(mixed) {
                self.diags.error(
                    Code::TYPE_MISMATCH,
                    span,
                    format!("mismatched types: expected `{}`, found `{}`", self.shown(mixed), self.shown(second.ty)),
                );
                return Err(());
            }
            return Ok(TExpr {
                ty: mixed,
                span,
                kind: TExprKind::VecChain { first: Box::new(gathered), second: Box::new(second) },
            });
        }
        if is_adapter(name) {
            self.push_step(&mut chain, name, args, span, expected)?;
            self.refuse_collection_demand_on_chain(&chain, expected, span)?;
            return self.chain_block(chain, Ask::Collect, span, expected);
        }
        if name == "iter" || name == "into_iter" || name == "iter_mut" {
            // A source call written on a value rather than at the root of a chain:
            // its sequence is already built, and it has no adapter to apply.
            self.iter_source_args(name, args, span)?;
            self.refuse_collection_demand_on_chain(&chain, expected, span)?;
            return self.chain_block(chain, Ask::Collect, span, expected);
        }
        match name {
            "collect" => {
                self.iter_no_args(args, span)?;
                // `collect::<T>()` writes the collection, and rustc reads that
                // before the position: a written target the slot disagrees with
                // is E0308 at the slot, and one nothing else names at all is
                // still the collection. Dropping it left the chain answering a
                // `Vec` of the item wherever the position did not happen to say
                // otherwise — `collect::<String>()` was a `Vec<char>`.
                let target = self.written_collect_target(written, span)?;
                self.chain_block(chain, Ask::Collect, span, target.or(expected))
            }
            "count" => {
                self.iter_no_args(args, span)?;
                self.chain_block(chain, Ask::Count, span, expected)
            }
            "sum" => {
                self.iter_no_args(args, span)?;
                // An integer or float variable is a number too: `xs.iter().sum()` with
                // an element nothing has settled yet is rustc's fallback, not a refusal.
                let summed = self.behind(chain.elem());
                if !self.representative(summed.ty(self.store)).is_numeric() {
                    refusal(
                        self.diags,
                        span,
                        &format!("a `sum` of `{}`: this build adds numbers and has no `Sum` trait", self.shown(summed.ty(self.store))),
                    );
                    return Err(());
                }

                self.chain_block(chain, Ask::Sum, span, expected)
            }
            "product" => {
                self.iter_no_args(args, span)?;
                // `product` is `sum`'s sibling: rustc's `Product<&i64> for i64`
                // multiplies the number behind the item, and the answer is the
                // number's own type. The seed is `1`, which is where the two
                // reductions part company — a caller that multiplied from zero
                // would answer zero for every sequence.
                let multiplied = self.behind(chain.elem());
                if !self.representative(multiplied.ty(self.store)).is_numeric() {
                    refusal(
                        self.diags,
                        span,
                        &format!("a `product` of `{}`: this build multiplies numbers and has no `Product` trait", self.shown(multiplied.ty(self.store))),
                    );
                    return Err(());
                }

                self.chain_block(chain, Ask::Product, span, expected)
            }
            "partition" => {
                if args.len() != 1 {
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this method takes 1 argument but {} were supplied", args.len()),
                    );
                    return Err(());
                }
                let want = FnSig {
                    unsafety: false,
                    params: vec![reference_to(self.store, chain.elem(), false)],
                    ret: Ty::Bool,
                };
                let (f, _) = self.iter_closure(&args[0], &want, None, span)?;
                self.chain_block(chain, Ask::Partition(f), span, expected)
            }
            "unzip" => {
                self.iter_no_args(args, span)?;
                self.chain_block(chain, Ask::Unzip, span, expected)
            }
            "for_each" => {
                if args.len() != 1 {
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this method takes 1 argument but {} were supplied", args.len()),
                    );
                    return Err(());
                }
                let want = FnSig { unsafety: false, params: vec![elem], ret: Ty::Unit };
                let (f, _) = self.iter_closure(&args[0], &want, None, span)?;
                self.chain_block(chain, Ask::ForEach(f), span, expected)
            }
            "last" => {
                self.iter_no_args(args, span)?;
                self.chain_block(chain, Ask::Last, span, expected)
            }
            "min_by_key" | "max_by_key" => {
                if args.len() != 1 {
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this method takes 1 argument but {} were supplied", args.len()),
                    );
                    return Err(());
                }
                let want = FnSig { unsafety: false, params: vec![reference_to(self.store, chain.elem(), false)], ret: self.fresh_generic(span) };
                let (f, key) = self.iter_closure(&args[0], &want, None, span)?;
                let key = self.settled(key);
                if !orders(self.store, key) {
                    self.diags.error(
                        Code::TRAIT_BOUND_NOT_SATISFIED,
                        span,
                        format!("the trait bound `{}: Ord` is not satisfied", self.shown(key)),
                    );
                    return Err(());
                }
                self.chain_block(chain, Ask::ExtremeByKey { f, key, later_wins: name == "max_by_key" }, span, expected)
            }
            "max" | "min" => {
                self.iter_no_args(args, span)?;
                // rustc's bound is `Item: Ord`, not `PartialOrd`, so a float is
                // one of the elements its `max` refuses — and the comparison the
                // loop makes has to be one this build lowers, which is the
                // numbers, a `char`, and text.
                let behind = self.behind(chain.elem()).ty(self.store);
                let ordered = self.representative(behind);
                if !orders(self.store, ordered) {
                    self.diags.error(
                        Code::TRAIT_BOUND_NOT_SATISFIED,
                        span,
                        format!("the trait bound `{}: Ord` is not satisfied", self.shown(ordered)),
                    );
                    return Err(());
                }
                self.chain_block(chain, if name == "max" { Ask::Max } else { Ask::Min }, span, expected)
            }
            "find" => {
                if args.len() != 1 {
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this method takes 1 argument but {} were supplied", args.len()),
                    );
                    return Err(());
                }
                // `find` is the one consumer whose predicate sees the item through a
                // borrow — rustc's `find<P: FnMut(&Self::Item) -> bool>` — so `|&x|`
                // over `usize` items binds `x: usize`, and `|x|` binds `x: &usize`.
                let want = FnSig {
                    unsafety: false,
                    params: vec![reference_to(self.store, chain.elem(), false)],
                    ret: Ty::Bool,
                };
                let (f, _) = self.iter_closure(&args[0], &want, None, span)?;
                self.chain_block(chain, Ask::Find(f), span, expected)
            }
            "find_map" => {
                if args.len() != 1 {
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this method takes 1 argument but {} were supplied", args.len()),
                    );
                    return Err(());
                }
                // rustc: `find_map<B, F>(self, f: F) where F: FnMut(Self::Item)
                // -> Option<B>`. The item reaches the closure by value, as
                // `filter_map`'s does — not through the borrow `find`'s takes — and
                // the first `Some` it answers ends the walk with that payload:
                // `filter_map`'s closure at `find`'s terminal.
                let want = FnSig { unsafety: false, params: vec![chain.elem().ty(self.store)], ret: self.fresh_generic(span) };
                // A position that writes the answer — `let r: Option<u32> = …` —
                // settles `B` the way rustc reads it, so the closure's body is
                // checked against it and `Some(9)` there is a `u32` rather than
                // rustc's fallback `i32`.
                let written = expected.map(|ty| self.representative(ty)).filter(|ty| matches!(ty, Ty::Option { .. } | Ty::OptRef { .. }));
                let (f, ret) = self.iter_closure(&args[0], &want, written, span)?;
                let answer = match self.representative(ret) {
                    Ty::Option { .. } | Ty::OptRef { .. } => ret,
                    _ => match written {
                        Some(written) => written,
                        // Nothing here names `B`, so rustc's own answer to a closure
                        // that hands a value where the signature wants `Option<B>`:
                        // `E0308`, against the `Option<_>` the position wrote.
                        None => {
                            self.diags.error(
                                Code::TYPE_MISMATCH,
                                span,
                                format!("mismatched types: expected `Option<_>`, found `{}`", self.shown(ret)),
                            );
                            return Err(());
                        }
                    },
                };
                let to = match self.option_item(answer) {
                    Some(Ok(elem)) => self.settle_elem(elem),
                    Some(Err(())) => {
                        refusal(
                            self.diags,
                            span,
                            &format!(
                                "a `find_map` whose payload this build has no element for (`{}`): a chain's `Option` holds a number, a `bool`, a `char`, text, a struct, a reference or a container",
                                self.shown(answer)
                            ),
                        );
                        return Err(());
                    }
                    None => {
                        self.diags.error(
                            Code::TYPE_MISMATCH,
                            span,
                            format!("mismatched types: expected `Option<_>`, found `{}`", self.shown(answer)),
                        );
                        return Err(());
                    }
                };
                self.chain_block(chain, Ask::FindMap(f, to), span, expected)
            }
            "next" => {
                self.iter_no_args(args, span)?;
                // An iterator bound to a name is advanced, not re-read: rustc's
                // `next` takes an element *out* of it. One written at an expression
                // has nothing to advance, so its answer is its first item. A `fuse`
                // never reaches here with a step of its own: a name bound to a chain
                // holds the chain's vector, and that vector is read with no steps.
                if chain.steps.is_empty() {
                    if let Some(bound) = chain.bound.clone() {
                        let elem = chain.elem();
                        self.check_place_can_write(&bound, span, false)?;
                        let ty = self.option_of_element(elem);
                        return Ok(TExpr {
                            ty,
                            span,
                            kind: TExprKind::Block(self.take_first(bound, elem, span)),
                        });
                    }
                }
                self.chain_block(chain, Ask::Next, span, expected)
            }
            // `peek()`: the item `next` would hand, without taking it — the
            // sequence's own `first`, which the checker already answers as
            // `Option<&Item>` for a `Vec`/slice place by a checked index read.
            // rustc's `peek` needs `&mut self` only because its answer borrows the
            // one-item cache; nothing is written here, so a shared binding peeks.
            "peek" => {
                self.iter_no_args(args, span)?;
                if chain.steps.is_empty() {
                    if let Some(bound) = chain.bound.clone() {
                        let elem = chain.elem();
                        return self.whole_sequence_call("first", bound, elem, Ty::Vec { elem }, span, None);
                    }
                }
                // A chain that is not a binding — a lookahead over steps that have
                // not run, or over a value written at the expression — would have to
                // be materialised to be read, and rustc refuses `peek` on a value
                // this build has already gathered for the same reason it refuses it
                // on a temporary: there is no iterator left to hold the cache.
                refusal(
                    self.diags,
                    span,
                    "a `peek` of a chain that is not bound to a name (bind the iterator with `let` first, because the answer borrows the binding)",
                );
                return Err(());
            }
            // `nth(n)`: rustc's `Iterator::nth` consumes the iterator up to the
            // n-th item and answers it, which is exactly the chain `skip(n).next()`
            // — the two steps this build already lowers, so nothing new reaches
            // MIR or either backend.
            "nth" => {
                let n = self.check_expr(&args[0], Some(usize_ty()))?;
                let n = self.coerce(span, usize_ty(), n)?;
                chain.steps.push(Step::Skip(n));
                self.chain_block(chain, Ask::Next, span, expected)
            }
            "fold" => {
                if args.len() != 2 {
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this method takes 2 arguments but {} were supplied", args.len()),
                    );
                    return Err(());
                }
                // The initial value is what the accumulator's type is: rustc's
                // `fold<B>` takes `B` from it, so a closure whose second answer is
                // something else is E0308 rather than a second guess.
                let init = self.check_expr(&args[0], None)?;
                // `fold` is the one consumer that hands the closure *two* values, and
                // the item's borrow does not survive that call: the accumulator and a
                // pointer are marshalled together and the closure reads a zero. Other
                // consumers take the item as written (`for_each`, `any`, `all`, `find`,
                // `position`, `map`, `filter`); until `fold` does too, a reference
                // there is refused by name rather than answered with a wrong number.
                let item_by_ref = matches!(args[1].kind, ExprKind::Closure(_))
                    && self.callable_sig_of_closure_arg(&args[1]).is_some_and(|sig| {
                        sig.params.get(1).is_some_and(|param| {
                            matches!(self.representative(*param), Ty::Ref { .. } | Ty::PrimRef { .. } | Ty::AppRef { .. } | Ty::RefTo { .. })
                        })
                    });
                if item_by_ref {
                    refusal(
                        self.diags,
                        span,
                        "a `fold` whose closure takes its item by reference (this build passes `fold`'s item by value: the accumulator and the item are marshalled together and a pointer does not survive that call, so `fold(|acc, n| acc + n)` is the spelling here and the reference form is refused rather than answered wrongly)",
                    );
                    return Err(());
                }
                let want = FnSig { unsafety: false, params: vec![init.ty, elem], ret: init.ty };
                let (f, _) = self.iter_closure(&args[1], &want, None, span)?;
                self.chain_block(chain, Ask::Fold { init, f }, span, expected)
            }
            "try_fold" => {
                if args.len() != 2 {
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this method takes 2 arguments but {} were supplied", args.len()),
                    );
                    return Err(());
                }
                let init = self.check_expr(&args[0], None)?;
                let acc_ty = self.settled_value(init.ty);
                let init = self.coerce(span, acc_ty, init)?;
                let Some(out) = ElemTy::of(self.store, self.representative(acc_ty)) else {
                    refusal(
                        self.diags,
                        span,
                        &format!(
                            "a `try_fold` whose initial value is `{}`, which this build's chain cannot hold as an element",
                            self.shown(acc_ty)
                        ),
                    );
                    return Err(());
                };
                let (option, _) = self.option_of(out);
                let want = FnSig { unsafety: false, params: vec![acc_ty, elem], ret: self.fresh_generic(span) };
                let (f, ret) = self.iter_closure(&args[1], &want, Some(option), span)?;
                if !matches!(self.representative(ret), Ty::Option { .. } | Ty::OptRef { .. }) {
                    refusal(
                        self.diags,
                        span,
                        &format!(
                            "a `try_fold` whose closure answers `{}` (this build lowers the `Option<B>` try type: the walk stops at the first `None`)",
                            self.shown(ret)
                        ),
                    );
                    return Err(());
                }
                self.chain_block(chain, Ask::TryFold { init, f, option, out }, span, expected)
            }
            "any" | "all" | "position" | "rposition" => {
                if args.len() != 1 {
                    self.diags.error(
                        Code::WRONG_ARG_COUNT,
                        span,
                        format!("this method takes 1 argument but {} were supplied", args.len()),
                    );
                    return Err(());
                }
                let want = FnSig { unsafety: false, params: vec![elem], ret: Ty::Bool };
                let (f, _) = self.iter_closure(&args[0], &want, None, span)?;
                let ask = match name {
                    "any" => Ask::Any(f),
                    "all" => Ask::All(f),
                    "rposition" => Ask::RPosition(f),
                    _ => Ask::Position(f),
                };
                self.chain_block(chain, ask, span, expected)
            }
            _ => unreachable!("apply_iter takes an iterator name only"),
        }
    }

    /// A source takes nothing either: `v.iter(1)` is rustc's E0061 for this method
    /// with one argument supplied.
    fn iter_source_args(&mut self, name: &str, args: &[ExprTree], span: Span) -> Result<(), ()> {
        if args.is_empty() {
            return Ok(());
        }
        let plural = if args.len() == 1 { "argument was" } else { "arguments were" };
        let _ = name;
        self.diags.error(
            Code::WRONG_ARG_COUNT,
            span,
            format!("this method takes 0 arguments but {} {plural} supplied", args.len()),
        );
        Err(())
    }

    /// A consumer that takes nothing: `collect`, `count`, `sum`, `last`, `next`.
    fn iter_no_args(&mut self, args: &[ExprTree], span: Span) -> Result<(), ()> {
        if args.is_empty() {
            return Ok(());
        }
        self.diags.error(
            Code::WRONG_ARG_COUNT,
            span,
            format!("this method takes 0 arguments but {} were supplied", args.len()),
        );
        Err(())
    }

    /// Whether the address a chain ends with could be a slot of the sequence it
    /// read, which is the only way a temporary source's buffer can be named after
    /// the block that declared it has ended.
    ///
    /// [`Chain::hands_the_sources_address`] asks the shape of the item — an
    /// `ElemTy` reference over a source whose slots hold values is an address of
    /// one of those slots. A `map` that answers a reference is where that shape
    /// stops being enough: `|p| &p.x` hands a field of the slot (`&X` out of a
    /// `&P`), while clap's `|id| self.find(id).expect(..)` hands `&Arg` out of an
    /// `&Id` slot — an address into the collection the lookup read, which nobody
    /// frees with this chain. The two are told apart by the types: a reference of
    /// type `&U` can only name a slot of a sequence of `T` when `U` is `T` itself
    /// or is reachable from it, field by field.
    ///
    /// Conservative in the one direction that matters: an answer that might name
    /// the slot keeps the refusal.
    fn item_could_name_the_sources_slots(&self, chain: &Chain, nested: bool) -> bool {
        if !chain.hands_the_sources_address(self.store, nested) {
            return false;
        }
        // A view — `&str`, `&[u8]`, a slice — reads its words out of the slot and
        // names whatever they named, which `hands_the_sources_address` already
        // answered for the source's own element. It has no pointee to compare.
        let Some(pointee) = chain.elem().pointee(self.store) else {
            return true;
        };
        // A slot that owns a buffer can hand an interior address out through a
        // method the layout walk cannot follow — a table's `get`, a handle's
        // `deref` — so only a source of plain slots is read this way. `Id` and
        // `Arg` are such slots: a `&str` and numbers.
        let source = chain.source.elem().ty(self.store);
        if self.holds_buffer(source) {
            return true;
        }
        self.slot_reaches(source, pointee.ty(self.store), 0)
    }

    /// Whether a reference to `to` could name a slot of a sequence of `from`:
    /// `from` itself, one of its fields, or a member of the container it is.
    /// `true` whenever this build cannot see the layout, so the caller refuses
    /// rather than accepting a chain that reads freed words.
    fn slot_reaches(&self, from: Ty, to: Ty, depth: u32) -> bool {
        if depth > 6 {
            return true;
        }
        let from = self.representative(from);
        let to = self.representative(to);
        if from == to {
            return true;
        }
        match from {
            Ty::Adt(def) => match self.res.layout(def) {
                Some(layout) => layout
                    .variants
                    .iter()
                    .any(|variant| variant.fields.iter().any(|field| self.slot_reaches(*field, to, depth + 1))),
                None => true,
            },
            Ty::Tuple(index) => match self.store.tuple_of(index).map(<[Ty]>::to_vec) {
                Some(members) => members.iter().any(|member| self.slot_reaches(*member, to, depth + 1)),
                None => true,
            },
            Ty::Array { elem, .. } | Ty::ArrayParam { elem, .. } | Ty::Option { elem } | Ty::Vec { elem } => {
                self.slot_reaches(elem.ty(self.store), to, depth + 1)
            }
            Ty::String => matches!(to, Ty::Str | Ty::Slice { .. }),
            // A view names the bytes it was cut from and nothing else: `&str` is
            // a `u8` (and a `char`'s scalar), and a `&[T]` is a `T`. A borrow of
            // a struct reaches the struct's own fields, one step through the
            // pointer.
            Ty::Str => matches!(to, Ty::Str | Ty::Slice { .. } | Ty::Char | Ty::Int(IntTy::U8) | Ty::Int(IntTy::I8)),
            Ty::Slice { elem, .. } => {
                self.slot_reaches(elem.ty(self.store), to, depth + 1) || matches!(to, Ty::Str | Ty::Slice { .. })
            }
            Ty::Ref { def, .. } => self.slot_reaches(Ty::Adt(def), to, depth + 1),
            Ty::PrimRef { elem, .. } => self.slot_reaches(elem.ty(self.store), to, depth + 1),
            Ty::RefTo { pointee, .. } => match self.store.pointee_of(pointee) {
                Some(behind) => self.slot_reaches(behind, to, depth + 1),
                None => true,
            },
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Unit | Ty::Never => false,
            _ => true,
        }
    }

    /// Whether a value is the `Result<Vec<T>, E>` block a chain above lowered:
    /// the outer `collect` that named the collection hands it on rather than
    /// gathering it a second time.
    fn is_chain_result(&self, value: &TExpr) -> bool {
        if !matches!(value.kind, TExprKind::Block(_)) {
            return false;
        }
        let Some(prelude) = self.store.prelude else { return false };
        let Some((template, parts)) = self.res.decompose(self.representative(value.ty)) else { return false };
        template == prelude.result
            && parts.len() == 2
            && matches!(self.representative(parts[0]), Ty::Vec { .. })
    }

    /// The plan a `collect::<Result<Vec<T>, E>>()` target and a chain of
    /// `Result<T, E>` items make: the two variant slots the walk tests and the
    /// `Result<Vec<T>, E>` it builds. `None` for every other target, which leaves
    /// the collection to the vector and `String` paths.
    fn result_collect_plan(&mut self, want: Ty, item: ElemTy, span: Span) -> Result<Option<ResultCollectPlan>, ()> {
        let Some(prelude) = self.store.prelude else { return Ok(None) };
        let want = self.representative(want);
        let Some((template, args)) = self.res.decompose(want) else { return Ok(None) };
        if template != prelude.result || args.len() != 2 {
            return Ok(None);
        }
        let Ty::Vec { elem: want_elem } = self.representative(args[0]) else { return Ok(None) };
        let item_ty = self.representative(item.ty(self.store));
        let mismatch = |diags: &mut busty_diag::Diags, shown: String, item: String| {
            diags.error(
                Code::TRAIT_NOT_IMPLEMENTED,
                span,
                format!("a value of type `{shown}` cannot be built from an iterator over elements of type `{item}`"),
            );
        };
        let Some((item_def, item_args)) = self.res.decompose(item_ty) else {
            mismatch(self.diags, self.shown(want), self.shown(item_ty));
            return Err(());
        };
        if item_def != prelude.result || item_args.len() != 2 {
            mismatch(self.diags, self.shown(want), self.shown(item_ty));
            return Err(());
        }
        let item_ok_ty = self.representative(item_args[0]);
        let item_err_ty = self.representative(item_args[1]);
        if self.unify(want_elem.ty(self.store), item_ok_ty).is_none() || self.unify(args[1], item_err_ty).is_none() {
            mismatch(self.diags, self.shown(want), self.shown(item_ty));
            return Err(());
        }
        let item_ok_ty = self.representative(item_ok_ty);
        let item_err_ty = self.representative(item_err_ty);
        let Some(ok_elem) = ElemTy::of(self.store, item_ok_ty) else {
            mismatch(self.diags, self.shown(want), self.shown(item_ty));
            return Err(());
        };
        let vec_ty = Ty::Vec { elem: ok_elem };
        let inst = vec![vec_ty, item_err_ty];
        let ty = self.res.app(prelude.result, inst.clone());
        let layout = self.res.layout(prelude.result).ok_or(())?;
        let slot_of = |variant: u32| -> Result<(u32, i128), ()> {
            let row = layout.variants.get(variant as usize).ok_or(())?;
            Ok((row.first, row.tag))
        };
        let (ok_slot, ok_tag) = slot_of(prelude.ok)?;
        let (err_slot, err_tag) = slot_of(prelude.err)?;
        Ok(Some(ResultCollectPlan {
            def: prelude.result,
            inst,
            ty,
            ok: prelude.ok,
            err: prelude.err,
            ok_slot,
            err_slot,
            ok_tag,
            err_tag,
            ok_elem,
            vec_ty,
            item_ok_ty,
            err_ty: item_err_ty,
        }))
    }

    /// One chain lowered: the block that walks it and answers with the consumer's
    /// value.
    /// The element of a `HashSet` target that a chain can collect into.
    fn hashset_collect_elem(&self, ty: Ty) -> Option<Ty> {
        let Ty::Adt(def) = self.representative(ty) else { return None };
        let (kind, params) = self.res.builtin_kind(def)?;
        if !matches!(kind, busty_store::BuiltinKind::HashSet) {
            return None;
        }
        let &elem = params.first()?;
        (self.map_key_width(elem).is_some() || self.text_hash_key(elem)).then_some(elem)
    }

    fn chain_block(&mut self, mut chain: Chain, ask: Ask, span: Span, expected: Option<Ty>) -> Result<TExpr, ()> {
        // The type the position asks for is what settles an item nothing else did:
        // `let v: Vec<i64> = xs.iter().map(|x| x * 2).collect();` reads the `Vec<i64>`
        // the way rustc's `collect` does, through the elements.
        if let Some(want) = expected.map(|ty| self.representative(ty)) {
            let item = chain.elem().ty(self.store);
            let target = match (want, &ask) {
                (Ty::Vec { elem }, Ask::Collect) => Some(elem.ty(self.store)),
                (Ty::Int(_) | Ty::Float(_), Ask::Sum | Ask::Product) => Some(want),
                // `max`'s and `min`'s answer is `Option<Item>`, and what a
                // written one settles is the item behind the option — the
                // pointee, for a chain over a borrowed sequence.
                (Ty::Option { elem }, Ask::Max | Ask::Min) | (Ty::OptRef { elem, .. }, Ask::Max | Ask::Min) => {
                    Some(elem.ty(self.store))
                }
                _ => None,
            };
            // `iter().sum::<i64>()` adds the values *behind* the items: rustc's
            // `impl Sum<&i64> for i64`, which is what a chain over a borrowed
            // sequence has, so the demand settles the pointee rather than the
            // reference.
            let item = match ask {
                Ask::Sum | Ask::Product | Ask::Max | Ask::Min => self.behind(chain.elem()).ty(self.store),
                _ => item,
            };
            if let Some(target) = target {
                self.unify(item, target);
            }
        }
        // Everything still open settles on rustc's fallback before a loop is built:
        // a loop's locals and vectors carry the element type, not a variable.
        let mut settled = Vec::with_capacity(chain.steps.len());
        for step in std::mem::take(&mut chain.steps) {
            settled.push(match step {
                Step::Map { f, to, by_ref } => Step::Map { f, to: self.settle_elem(to), by_ref },
                // The pair was interned when the adapter was written, before the
                // item's own variable had settled (`xs.iter().enumerate()` over an
                // unsuffixed literal). Re-interning with the settled members keeps
                // one spelling of the pair rather than a variable inside it.
                Step::Enumerate { tuple } => {
                    let members: Vec<Ty> = self.store.tuple_of(tuple).map(<[Ty]>::to_vec).unwrap_or_default();
                    let mut settled_members: Vec<Ty> = Vec::with_capacity(members.len());
                    for member in &members {
                        settled_members.push(ElemTy::of(self.store, self.representative(*member)).map(|elem| self.settle_elem(elem).ty(self.store)).unwrap_or(*member));
                    }
                    let tuple = match settled_members == members {
                        true => tuple,
                        false => self.store.intern_tuple(&settled_members),
                    };
                    Step::Enumerate { tuple }
                }
                other => other,
            });
        }
        chain.steps = settled;
        let elems = chain.elems();
        let item = chain.elem();
        let mut block = chain.prelude.clone();
        let prepared = self.prepare(&chain, &mut block, span);
        let mut from_iter_target: Option<(Ty, busty_resolve::Method, Vec<Ty>)> = None;
        let (terminal, ty) = match ask {
            Ask::Collect => {
                if let Some(set_ty) = expected.map(|ty| self.representative(ty)) {
                    if let Some(elem) = self.hashset_collect_elem(set_ty) {
                        let out = self.mint(set_ty, true, span);
                        block.push(TStmt::Let {
                            local: out,
                            init: Some(TExpr { ty: set_ty, span, kind: TExprKind::HashSetNew { elem } }),
                        });
                        self.locals[out as usize].moved = true;
                        let terminal = Terminal::CollectSet { out };
                        self.run(Input::Source(chain.source), &prepared, &elems, item, &terminal, span, &mut block)?;
                        return self.finish_chain(block, &terminal, set_ty, span);
                    }
                }
                if let Some(want) = expected.map(|ty| self.representative(ty)) {
                    if let Some(plan) = self.result_collect_plan(want, item, span)? {
                        let out = self.mint(plan.vec_ty, true, span);
                        block.push(TStmt::Let { local: out, init: Some(vec_new(plan.ok_elem, span)) });
                        let failed = self.mint(Ty::Bool, true, span);
                        block.push(TStmt::Let { local: failed, init: Some(flag(false, span)) });
                        let result = self.mint(plan.ty, true, span);
                        block.push(TStmt::Let { local: result, init: None });
                        let terminal = Terminal::CollectResult {
                            out,
                            result,
                            failed,
                            result_def: plan.def,
                            result_inst: plan.inst.clone(),
                            result_ty: plan.ty,
                            ok: plan.ok,
                            err: plan.err,
                            ok_slot: plan.ok_slot,
                            err_slot: plan.err_slot,
                            ok_tag: plan.ok_tag,
                            err_tag: plan.err_tag,
                            item_ok_ty: plan.item_ok_ty,
                            err_ty: plan.err_ty,
                        };
                        self.run(Input::Source(chain.source), &prepared, &elems, item, &terminal, span, &mut block)?;
                        let ok_value = TExpr {
                            ty: plan.ty,
                            span,
                            kind: TExprKind::Struct {
                                def: plan.def,
                                inst: plan.inst.clone(),
                                variant: Some(plan.ok),
                                fields: vec![read(out, plan.vec_ty, span)],
                            },
                        };
                        let done = TBlock { stmts: vec![assign(result, ok_value, span)], tail: None, ty: Ty::Unit, diverges: false };
                        block.push(if_stmt(read(failed, Ty::Bool, span), done, true, span));
                        self.locals[out as usize].moved = true;
                        self.locals[result as usize].moved = true;
                        return self.finish_chain(block, &terminal, plan.ty, span);
                    }
                }
                // A chain hands the addresses of the slots its source holds, and a
                // source that is a *temporary the chain's own block declares* —
                // `vec![1, 2, 3].iter()`, an array literal — frees that buffer where
                // the block ends. A collection built from those addresses, and the
                // `for` head that walks one, would read a buffer nothing owns any
                // more. rustc refuses the collection (E0716) and extends the
                // temporary for the loop; this build refuses both by name, which is
                // the one answer that cannot be wrong.
                //
                // What dies with the block is the buffer, so the item has to be an
                // address *out of it* — `hands_the_sources_address`, beside
                // `escapes`: a `&str` a closure lifted out of a slot that held a
                // `&Command` names the `Command`, not the temporary. A `map` that
                // answers a reference is the same question one call deeper
                // (`item_could_name_the_sources_slots`): `|p| &p.x` projects out of
                // the slot, while `|id| self.find(id).expect(..)` — clap's
                // `command.rs` — answers an address from somewhere the walk never
                // read, which dies with nobody.
                // rustc promotes an array of plain data into read-only memory, so a
                // chain over one reads what outlives every block — every one of the
                // expensive halves below is about a buffer a statement *frees*.
                let temporary = chain.source_temporary();
                let promotable = temporary.is_some_and(|(ty, _)| source_is_promotable(self.store, ty));
                if chain.escapes() && self.item_could_name_the_sources_slots(&chain, !promotable) {
                    match (promotable, temporary) {
                        // A vector, a `String` or a call's answer owns a buffer the
                        // statement frees, and rustc's own answer to every one of
                        // those is this sentence: the temporary dies while the value
                        // the chain built still borrows it. `let it =
                        // vec![7u8].iter().enumerate();` — which this build used to
                        // accept and then read `48` out of freed heap — is rustc's
                        // E0716 reported at the temporary.
                        (false, Some((_, at))) => {
                            self.diags.error(Code::TEMPORARY_DROPPED, at, "temporary value dropped while borrowed".to_owned());
                        }
                        // A promoted array, or a source this walk cannot name: the
                        // shape is one this build does not implement, and saying so
                        // is true of a program rustc builds.
                        _ => refusal(
                            self.diags,
                            span,
                            "a chain over a temporary sequence that hands `&T` (the sequence is a temporary this chain's own block declares, so its elements' addresses do not outlive the block: bind the sequence to a name, or take the values out with `copied()`/`cloned()` first)",
                        ),
                    }
                    return Err(());
                }
                // rustc builds a collection only from items the collection accepts:
                // `Vec<i64>: FromIterator<&i64>` does not hold, so a chain whose
                // closure answers a reference cannot collect into the value's own
                // type. This build carries the value as the item, so without this
                // the program compiles into a different collection than the one
                // written; rustc's answer is E0277, and so is this.
                // A chain over a borrowed sequence hands `&T` where the collection
                // named `Vec<T>`, which rustc refuses with the same sentence: the
                // items are references and the collection is of values.
                if let (Some(Ty::Vec { elem }), Some(behind)) =
                    (expected.map(|ty| self.representative(ty)), item.pointee(self.store))
                {
                    if self.representative(behind.ty(self.store)) == self.representative(elem.ty(self.store)) {
                        self.diags.error(
                            Code::TRAIT_NOT_IMPLEMENTED,
                            span,
                            format!(
                                "a value of type `{}` cannot be built from an iterator over elements of type `{}`",
                                self.shown(Ty::Vec { elem }),
                                self.shown(item.ty(self.store))
                            ),
                        );
                        return Err(());
                    }
                }
                if let (Some(action), Some(Ty::Vec { elem })) = (chain.steps.last(), expected.map(|ty| self.representative(ty))) {
                    if let Step::Map { by_ref: Some(answer), .. } = action {
                        let answer = self.representative(*answer);
                        let pointee = match answer {
                            Ty::Ref { def, .. } => Some(Ty::Adt(def)),
                            Ty::PrimRef { elem, .. } => Some(elem.ty(self.store)),
                            Ty::AppRef { app, .. } => Some(Ty::App(app)),
                            Ty::RefTo { pointee, .. } => self.store.pointee_of(pointee),
                            _ => None,
                        };
                        if pointee.is_some_and(|pointee| self.representative(pointee) == self.representative(elem.ty(self.store))) {
                            self.diags.error(
                                Code::TRAIT_NOT_IMPLEMENTED,
                                span,
                                format!(
                                    "a value of type `{}` cannot be built from an iterator over elements of type `{}`",
                                    self.shown(Ty::Vec { elem }),
                                    self.shown(answer)
                                ),
                            );
                            return Err(());
                        }
                    }
                }
                // rustc builds a collection only out of the items it accepts, and
                // a chain whose item is not the collection's element is
                // `FromIterator`'s bound failing — never a plain type mismatch:
                // `Vec<i64>` from `&&i64` items says "a value of type `Vec<i64>`
                // cannot be built from an iterator over elements of type `&&i64`".
                if let Some(Ty::Vec { elem }) = expected.map(|ty| self.representative(ty)) {
                    let wanted = self.representative(elem.ty(self.store));
                    let item_now = self.representative(item.ty(self.store));
                    // An item still holding an open integer — `(1..=3).zip(1..=6)`
                    // written into a `Vec<(i32, i32)>` — settles on the
                    // collection's element, exactly as an open item below does. The
                    // bound fails only where the two *cannot* be one type: a `Vec<T>`
                    // demanded of a chain over `u32` items is a `T` this chain
                    // settles, which is what rustc's inference does before it checks
                    // `FromIterator`.
                    let item_now = match self.unify(wanted, item_now) {
                        Some(joined) => self.representative(joined),
                        None => item_now,
                    };
                    if wanted != item_now {
                        self.diags.error(
                            Code::TRAIT_NOT_IMPLEMENTED,
                            span,
                            format!(
                                "a value of type `{}` cannot be built from an iterator over elements of type `{}`",
                                self.shown(Ty::Vec { elem }),
                                self.shown(item_now)
                            ),
                        );
                        return Err(());
                    }
                }
                // `String: FromIterator<char>` — the one collection here whose item
                // is a scalar rather than a copy of a slot. rustc refuses every
                // other item with the same E0277 it uses for a vector, so a
                // `String` from `&char` items is refused rather than quietly
                // formatting them.
                if let Some(Ty::String) = expected.map(|ty| self.representative(ty)) {
                    let item_now = self.representative(item.ty(self.store));
                    // alloc has both `FromIterator<char>` and
                    // `FromIterator<&char> for String`; the reference is copied
                    // through, exactly as `copied()` would.
                    let scalar = item_now == Ty::Char
                        || item.pointee(self.store).is_some_and(|behind| self.representative(behind.ty(self.store)) == Ty::Char);
                    if !scalar {
                        self.diags.error(
                            Code::TRAIT_NOT_IMPLEMENTED,
                            span,
                            format!(
                                "a value of type `String` cannot be built from an iterator over elements of type `{}`",
                                self.shown(item_now)
                            ),
                        );
                        return Err(());
                    }
                    let out = self.mint(Ty::String, true, span);
                    block.push(TStmt::Let { local: out, init: Some(TExpr { ty: Ty::String, span, kind: TExprKind::StringNew }) });
                    // The text's buffer leaves the block with the value, as a
                    // vector's does.
                    self.locals[out as usize].moved = true;
                    let terminal = Terminal::CollectString { out };
                    self.run(Input::Source(chain.source), &prepared, &elems, item, &terminal, span, &mut block)?;
                    return self.finish_chain(block, &terminal, Ty::String, span);
                }
                if let Some(want) = expected.map(|ty| self.representative(ty)) {
                    if !matches!(want, Ty::Vec { .. } | Ty::String) {
                        from_iter_target = self.collect_from_iter(want, item, span);
                    }
                }
                let out = self.mint(Ty::Vec { elem: item }, true, span);
                block.push(TStmt::Let { local: out, init: Some(vec_new(item, span)) });
                // The block's tail is this local, so its buffer leaves the block with
                // the value: the frame must not free it a second time.
                self.locals[out as usize].moved = true;
                (Terminal::Collect { out }, Ty::Vec { elem: item })
            }
            Ask::Count => {
                let n = self.mint(usize_ty(), true, span);
                block.push(TStmt::Let { local: n, init: Some(int(0, usize_ty(), span)) });
                (Terminal::Count { n }, usize_ty())
            }
            Ask::Sum | Ask::Product => {
                // `iter().sum()` adds the values behind the items: rustc's
                // `Sum<&i64>` takes the reference and adds the number, and the
                // answer is the number's own type rather than the reference's.
                // `product` is the same shape one operator over, seeded at `1`
                // rather than `0`.
                let summed = self.behind(item).ty(self.store);
                let acc = self.mint(summed, true, span);
                let seed = match ask {
                    Ask::Product => one(summed, span),
                    _ => zero(summed, span),
                };
                block.push(TStmt::Let { local: acc, init: Some(seed) });
                let terminal = match ask {
                    Ask::Product => Terminal::Product { acc },
                    _ => Terminal::Sum { acc },
                };
                (terminal, summed)
            }
            Ask::Partition(f) => {
                let vec_ty = Ty::Vec { elem: item };
                let left = self.mint(vec_ty, true, span);
                block.push(TStmt::Let { local: left, init: Some(vec_new(item, span)) });
                let right = self.mint(vec_ty, true, span);
                block.push(TStmt::Let { local: right, init: Some(vec_new(item, span)) });
                let f_ty = f.ty;
                let f_local = self.mint(f_ty, true, span);
                block.push(TStmt::Let { local: f_local, init: Some(f) });
                let row = self.store.intern_tuple(&[vec_ty, vec_ty]);
                (Terminal::Partition { left, right, f: f_local, f_ty }, Ty::Tuple(row))
            }
            Ask::Unzip => {
                let item_ty = self.representative(item.ty(self.store));
                let Ty::Tuple(row) = item_ty else {
                    self.diags.error(
                        Code::TYPE_MISMATCH,
                        span,
                        format!("mismatched types: `unzip` needs a tuple item, found `{}`", self.shown(item_ty)),
                    );
                    return Err(());
                };
                let members = self.store.tuple_of(row).map(<[Ty]>::to_vec).unwrap_or_default();
                let [first_ty, second_ty] = members.as_slice() else {
                    self.diags.error(
                        Code::PATTERN_FIELD_COUNT,
                        span,
                        format!("this `unzip` item has {} elements, but a pair has 2", members.len()),
                    );
                    return Err(());
                };
                let (first_ty, second_ty) = (self.representative(*first_ty), self.representative(*second_ty));
                let (Some(first_elem), Some(second_elem)) =
                    (ElemTy::of(self.store, first_ty), ElemTy::of(self.store, second_ty))
                else {
                    refusal(
                        self.diags,
                        span,
                        &format!("an `unzip` of `{}` elements this build cannot hold", self.shown(item_ty)),
                    );
                    return Err(());
                };
                let left_ty = Ty::Vec { elem: first_elem };
                let right_ty = Ty::Vec { elem: second_elem };
                let left = self.mint(left_ty, true, span);
                block.push(TStmt::Let { local: left, init: Some(vec_new(first_elem, span)) });
                let right = self.mint(right_ty, true, span);
                block.push(TStmt::Let { local: right, init: Some(vec_new(second_elem, span)) });
                let row = self.store.intern_tuple(&[left_ty, right_ty]);
                (Terminal::Unzip { left, right, first_ty, second_ty }, Ty::Tuple(row))
            }
            Ask::ExtremeByKey { f, key, later_wins } => {
                let (option, payload) = self.option_of(item);
                let r = self.mint(option, true, span);
                let none = TExpr { ty: option, span, kind: TExprKind::None { elem: payload } };
                block.push(TStmt::Let { local: r, init: Some(none) });
                let best = self.mint(item.ty(self.store), true, span);
                block.push(TStmt::Let { local: best, init: None });
                let best_key = self.mint(key, true, span);
                block.push(TStmt::Let { local: best_key, init: None });
                let seen = self.mint(Ty::Bool, true, span);
                block.push(TStmt::Let { local: seen, init: Some(flag(false, span)) });
                let f_ty = f.ty;
                let f_local = self.mint(f_ty, true, span);
                block.push(TStmt::Let { local: f_local, init: Some(f) });
                (Terminal::BestByKey { r, best, best_key, seen, f: f_local, f_ty, key, later_wins }, option)
            }
            Ask::Max | Ask::Min => {
                // The best item is held at the item's own type — the *address* for
                // a chain over a borrowed sequence, which is what makes the answer
                // point at the element rustc's does rather than at a copy of it.
                // It has no initial value to be given (no element type has a
                // "smallest possible" one), so the slot is declared empty and
                // `seen` says whether a turn has written it.
                let (option, payload) = self.option_of(item);
                let r = self.mint(option, true, span);
                let none = TExpr { ty: option, span, kind: TExprKind::None { elem: payload } };
                block.push(TStmt::Let { local: r, init: Some(none) });
                let best = self.mint(item.ty(self.store), true, span);
                block.push(TStmt::Let { local: best, init: None });
                let seen = self.mint(Ty::Bool, true, span);
                block.push(TStmt::Let { local: seen, init: Some(flag(false, span)) });
                (Terminal::Best { r, best, seen, later_wins: matches!(ask, Ask::Max) }, option)
            }
            Ask::ForEach(f) => {
                let f_ty = f.ty;
                let local = self.mint(f_ty, true, span);
                block.push(TStmt::Let { local, init: Some(f) });
                (Terminal::ForEach { f: local, f_ty }, Ty::Unit)
            }
            Ask::Find(f) => {
                let f_ty = f.ty;
                let local = self.mint(f_ty, true, span);
                block.push(TStmt::Let { local, init: Some(f) });
                let (option, elem) = self.option_of(item);
                let r = self.mint(option, true, span);
                let none = TExpr { ty: option, span, kind: TExprKind::None { elem } };
                block.push(TStmt::Let { local: r, init: Some(none) });
                (Terminal::Find { r, f: local, f_ty }, option)
            }
            Ask::FindMap(f, to) => {
                // The answer is the option itself, not an option wrapped around the
                // item: `B` is the closure's to name, and `find`'s `Option<Item>` is
                // the same declaration over a payload the walk decided.
                let f_ty = f.ty;
                let local = self.mint(f_ty, true, span);
                block.push(TStmt::Let { local, init: Some(f) });
                let (option, elem) = self.option_of(to);
                let r = self.mint(option, true, span);
                let none = TExpr { ty: option, span, kind: TExprKind::None { elem } };
                block.push(TStmt::Let { local: r, init: Some(none) });
                (Terminal::FindMap { r, f: local, f_ty, to }, option)
            }
            Ask::Last | Ask::Next => {
                let (option, elem) = self.option_of(item);
                let r = self.mint(option, true, span);
                let none = TExpr { ty: option, span, kind: TExprKind::None { elem } };
                block.push(TStmt::Let { local: r, init: Some(none) });
                let terminal = match ask {
                    Ask::Last => Terminal::Last { r },
                    _ => Terminal::Next { r },
                };
                (terminal, option)
            }
            Ask::Fold { init, f } => {
                // The accumulator's type is the initial value's, settled as an item
                // is: `fold(0, |a, x| a + x)` over `i64`s is an `i64` because the
                // addition says so.
                let acc_ty = self.settled_value(init.ty);
                let init = self.coerce(span, acc_ty, init)?;
                let acc = self.mint(acc_ty, true, span);
                block.push(TStmt::Let { local: acc, init: Some(init) });
                let f_ty = f.ty;
                let local = self.mint(f_ty, true, span);
                block.push(TStmt::Let { local, init: Some(f) });
                (Terminal::Fold { acc, f: local, f_ty }, acc_ty)
            }
            Ask::TryFold { init, f, option, out } => {
                let acc_ty = self.settled_value(init.ty);
                let init = self.coerce(span, acc_ty, init)?;
                let acc = self.mint(acc_ty, true, span);
                block.push(TStmt::Let { local: acc, init: Some(init) });
                let f_ty = f.ty;
                let local = self.mint(f_ty, true, span);
                block.push(TStmt::Let { local, init: Some(f) });
                let r = self.mint(option, true, span);
                let start = self.some_of(read(acc, acc_ty, span), out, span);
                block.push(TStmt::Let { local: r, init: Some(start) });
                (Terminal::TryFold { acc, r, f: local, f_ty, out }, option)
            }
            Ask::Any(f) => self.flag_terminal(f, false, &mut block, span),
            Ask::All(f) => self.flag_terminal(f, true, &mut block, span),
            Ask::Position(f) => {
                let f_ty = f.ty;
                let local = self.mint(f_ty, true, span);
                block.push(TStmt::Let { local, init: Some(f) });
                let elem = ElemTy::Int(IntTy::Usize);
                let r = self.mint(Ty::Option { elem }, true, span);
                let none = TExpr { ty: Ty::Option { elem }, span, kind: TExprKind::None { elem } };
                block.push(TStmt::Let { local: r, init: Some(none) });
                let count = self.mint(usize_ty(), true, span);
                block.push(TStmt::Let { local: count, init: Some(int(0, usize_ty(), span)) });
                (Terminal::Position { r, f: local, f_ty, count, last: false }, Ty::Option { elem })
            }
            Ask::RPosition(f) => {
                let f_ty = f.ty;
                let local = self.mint(f_ty, true, span);
                block.push(TStmt::Let { local, init: Some(f) });
                let elem = ElemTy::Int(IntTy::Usize);
                let r = self.mint(Ty::Option { elem }, true, span);
                let none = TExpr { ty: Ty::Option { elem }, span, kind: TExprKind::None { elem } };
                block.push(TStmt::Let { local: r, init: Some(none) });
                let count = self.mint(usize_ty(), true, span);
                block.push(TStmt::Let { local: count, init: Some(int(0, usize_ty(), span)) });
                (Terminal::Position { r, f: local, f_ty, count, last: true }, Ty::Option { elem })
            }
        };
        self.run(Input::Source(chain.source), &prepared, &elems, item, &terminal, span, &mut block)?;
        // `max`/`min` lift the accumulator into the answer once, after the walk:
        // a chain that walked nothing never wrote it, and the answer is `None` —
        // rustc's `[].iter().max()` rather than a read of a slot nothing filled.
        if let Terminal::Best { r, best, seen, .. } | Terminal::BestByKey { r, best, seen, .. } = &terminal {
            let item_ty = item.ty(self.store);
            let lifted = self.some_of(read(*best, item_ty, span), item, span);
            let lift = TBlock { stmts: vec![assign(*r, lifted, span)], tail: None, ty: Ty::Unit, diverges: false };
            block.push(if_stmt(read(*seen, Ty::Bool, span), lift, false, span));
        }
        let collected = self.finish_chain(block, &terminal, ty, span)?;
        if let Some((target, method, inst)) = from_iter_target {
            let sig = self.shape_of_sig(&method.sig, &inst);
            let Some(param) = sig.params.first().copied() else { return Err(()) };
            let arg_ty = self.representative(collected.ty);
            let arg = self.coerce(span, param, collected)?;
            if self.unify(param, arg_ty).is_none() {
                refusal(self.diags, span, "a `collect` whose collection `FromIterator` does not accept this iterator's items");
                return Err(());
            }
            let inst: Vec<Ty> = inst.iter().map(|ty| self.settled(*ty)).collect();
            return Ok(TExpr { ty: target, span, kind: TExprKind::Call { callee: method.def, inst, args: vec![arg] } });
        }
        Ok(collected)
    }

    fn collect_from_iter(&mut self, target: Ty, item: ElemTy, span: Span) -> Option<(Ty, busty_resolve::Method, Vec<Ty>)> {
        let item_ty = item.ty(self.store);
        // `collect::<FlatSet<_>>()`: the hole is the collection's element, and
        // the chain's item is what it becomes. Instantiate the target at that
        // item so its `FromIterator` impl is the one the collection checks.
        let mut target = target;
        if !self.res.is_closed(target) {
            if let Some((template, args)) = self.res.decompose(target) {
                if args.len() == 1 && matches!(args[0], Ty::GenVar(_)) {
                    if let Some(def) = self.res.instantiate(&mut *self.store, template, &[item_ty]) {
                        target = Ty::Adt(def);
                    }
                }
            }
        }
        if matches!(target, Ty::GenVar(_) | Ty::IntVar(_) | Ty::FloatVar(_)) || !self.res.is_closed(target) {
            return None;
        }
        let trait_def = self.res.prelude_trait_def(&mut *self.store, "FromIterator")?;
        if !self.res.implements_args(self.store, target, trait_def, &[item_ty], &[], &[]) {
            return None;
        }
        let found = self.conversion_method(target, trait_def, &[item_ty], "from_iter", span);
        let (method, inst) = found?;
        Some((target, method, inst))
    }

    /// The block a chain became, with the consumer's answer read out of the loop's
    /// last statement: the local the terminal filled, of the type the chain
    /// answered. A `for_each` fills none, and the block is the unit it is.
    fn finish_chain(&mut self, block: Vec<TStmt>, terminal: &Terminal, ty: Ty, span: Span) -> Result<TExpr, ()> {
        // A collection this build builds for a chain is the chain's own type under
        // another name, and the only record of that is here: a `let` over one
        // marks the binding, an assignment into one is not a demand.
        if matches!(terminal, Terminal::Collect { .. } | Terminal::CollectSet { .. }) {
            self.materialised = Some(span);
        }
        let tail = match ty {
            Ty::Unit => None,
            _ => {
                if let Terminal::Partition { left, right, .. } | Terminal::Unzip { left, right, .. } = terminal {
                    self.locals[*left as usize].moved = true;
                    self.locals[*right as usize].moved = true;
                    let left_ty = self.locals[*left as usize].ty;
                    let right_ty = self.locals[*right as usize].ty;
                    Some(Box::new(TExpr {
                        ty,
                        span,
                        kind: TExprKind::Tuple(vec![read(*left, left_ty, span), read(*right, right_ty, span)]),
                    }))
                } else {
                    let result = match terminal {
                        Terminal::Collect { out } | Terminal::CollectString { out } | Terminal::CollectSet { out } => *out,
                        Terminal::CollectResult { result, .. } => *result,
                        Terminal::Count { n } => *n,
                        Terminal::Sum { acc } | Terminal::Product { acc } => *acc,
                        Terminal::Fold { acc, .. } => *acc,
                        Terminal::TryFold { r, .. } => *r,
                        Terminal::Last { r }
                        | Terminal::Next { r }
                        | Terminal::Find { r, .. }
                        | Terminal::FindMap { r, .. }
                        | Terminal::Best { r, .. }
                        | Terminal::BestByKey { r, .. } => *r,
                        Terminal::Any { r, .. } | Terminal::All { r, .. } | Terminal::Position { r, .. } => *r,
                        Terminal::Partition { .. } | Terminal::Unzip { .. } => {
                            unreachable!("a partition or unzip answer is a tuple")
                        }
                        Terminal::ForEach { .. } => unreachable!("a `for_each` has no value"),
                    };
                    Some(Box::new(read(result, ty, span)))
                }
            }
        };
        Ok(TExpr { ty, span, kind: TExprKind::Block(TBlock { stmts: block, tail, ty, diverges: false }) })
    }

    /// The declarations `any` and `all` need: the test, and the answer it starts
    /// at — `false` for `any`, `true` for `all`.
    fn flag_terminal(&mut self, f: TExpr, start: bool, block: &mut Vec<TStmt>, span: Span) -> (Terminal, Ty) {
        let f_ty = f.ty;
        let local = self.mint(f_ty, true, span);
        block.push(TStmt::Let { local, init: Some(f) });
        let r = self.mint(Ty::Bool, true, span);
        block.push(TStmt::Let { local: r, init: Some(flag(start, span)) });
        let terminal = match start {
            true => Terminal::All { r, f: local, f_ty },
            false => Terminal::Any { r, f: local, f_ty },
        };
        (terminal, Ty::Bool)
    }

    /// The block's own declarations. Every closure, bound and counter is held in a
    /// local of the block, so a closure is built once and an argument is evaluated
    /// once — rustc evaluates `take(n)` once too.
    fn prepare(&mut self, chain: &Chain, block: &mut Vec<TStmt>, span: Span) -> Vec<Prepared> {
        let mut prepared = Vec::with_capacity(chain.steps.len());
        for step in &chain.steps {
            prepared.push(match step {
                Step::Map { f, by_ref, .. } => {
                    let local = self.mint(f.ty, true, span);
                    block.push(TStmt::Let { local, init: Some(f.clone()) });
                    Prepared::Map { f: local, f_ty: f.ty, by_ref: *by_ref }
                }
                Step::Filter { f } => {
                    let local = self.mint(f.ty, true, span);
                    block.push(TStmt::Let { local, init: Some(f.clone()) });
                    Prepared::Filter { f: local, f_ty: f.ty }
                }
                Step::SkipWhile { f } => {
                    let local = self.mint(f.ty, true, span);
                    block.push(TStmt::Let { local, init: Some(f.clone()) });
                    let stopped = self.mint(Ty::Bool, true, span);
                    block.push(TStmt::Let { local: stopped, init: Some(flag(false, span)) });
                    Prepared::SkipWhile { f: local, f_ty: f.ty, stopped }
                }
                Step::FilterMap { f, to } => {
                    let local = self.mint(f.ty, true, span);
                    block.push(TStmt::Let { local, init: Some(f.clone()) });
                    Prepared::FilterMap { f: local, f_ty: f.ty, to: *to }
                }
                Step::Take(n) | Step::Skip(n) => {
                    let bound = self.mint(usize_ty(), false, span);
                    block.push(TStmt::Let { local: bound, init: Some(n.clone()) });
                    let count = self.mint(usize_ty(), true, span);
                    block.push(TStmt::Let { local: count, init: Some(int(0, usize_ty(), span)) });
                    match step {
                        Step::Take(_) => Prepared::Take { n: bound, count },
                        _ => Prepared::Skip { n: bound, count },
                    }
                }
                Step::Enumerate { .. } => {
                    let count = self.mint(usize_ty(), true, span);
                    block.push(TStmt::Let { local: count, init: Some(int(0, usize_ty(), span)) });
                    Prepared::Enumerate { count }
                }
                Step::Copied { to, .. } => Prepared::Copied { to: *to },
                Step::Zip { vec, elem, .. } => {
                    let local = self.mint(vec.ty, true, span);
                    block.push(TStmt::Let { local, init: Some(vec.clone()) });
                    let index = self.mint(usize_ty(), true, span);
                    block.push(TStmt::Let { local: index, init: Some(int(0, usize_ty(), span)) });
                    Prepared::Zip { vec: local, elem: *elem, index }
                }
                Step::FlatMap { f, inner } => {
                    let local = self.mint(f.ty, true, span);
                    block.push(TStmt::Let { local, init: Some(f.clone()) });
                    Prepared::FlatMap { f: local, f_ty: f.ty, inner: *inner }
                }
                Step::Flatten { to } => Prepared::Flatten { to: *to },
                Step::Rev => Prepared::Rev,
                Step::Fuse => Prepared::Fuse,
            });
        }
        prepared
    }

    /// The loops of one chain. `rev` is the boundary: everything before it is
    /// materialised into a vector and reversed, and everything after walks that
    /// reversal.
    #[allow(clippy::too_many_arguments)]
    /// The item as the closure at `f_ty` takes it. The chain carries items by
    /// value, so a closure written `|n: &u16|` declared a *pointer*: passing the
    /// value where a pointer was declared makes the body dereference a payload that
    /// was never an address — a one-word read of two bytes, which crashes or, when
    /// it happens to survive, answers wrongly. The closure's own parameter decides
    /// how the item is passed, and this is the one place that answers it.
    /// The signature a closure literal written at `expr` would have, read from its
    /// written parameter types only: `fold` asks this before it checks the closure,
    /// because a shape it cannot answer is refused rather than checked.
    fn callable_sig_of_closure_arg(&mut self, expr: &ExprTree) -> Option<FnSig> {
        let ExprKind::Closure(payload) = &expr.kind else { return None };
        let mut params = Vec::with_capacity(payload.params.len());
        for param in &payload.params {
            // A parameter written without a type (`|acc, n: &u16|`) is not a
            // refusal: `Unit` here means "nothing written", which no reference
            // pattern matches.
            let ty = match &param.ty {
                Some(ty) => self.ty_of(ty, param.span)?,
                None => Ty::Unit,
            };
            params.push(ty);
        }
        Some(FnSig { unsafety: false, params, ret: Ty::Unit })
    }

    fn closure_item(&self, f_ty: Ty, cur: LocalId, cur_ty: Ty, span: Span) -> TExpr {
        let declared = self.callable_sig(f_ty).and_then(|sig| sig.params.first().copied());
        let wanted = declared.map(|ty| self.representative(ty));
        let (mutable, pointee) = match wanted {
            Some(Ty::Ref { def, mutable }) => (Some(mutable), Some(Ty::Adt(def))),
            Some(Ty::PrimRef { elem, mutable }) => (Some(mutable), Some(elem.ty(self.store))),
            Some(Ty::AppRef { app, mutable }) => (Some(mutable), Some(Ty::App(app))),
            Some(Ty::RefTo { pointee, mutable }) => (Some(mutable), self.store.pointee_of(pointee)),
            _ => (None, None),
        };
        // The item is already the closure's type — a chain over elements that own a
        // buffer carries its item as the address of the element (#815), so `&Arg`
        // meets `&Arg` and nothing has to be added. Only a closure that declares a
        // reference *to* the item — `|n: &u16|` over `u16` items — is asking for an
        // address this loop has to take.
        let asks_for_the_item = pointee.is_some_and(|pointee| {
            self.representative(pointee) == self.representative(cur_ty)
        });
        match (mutable, declared) {
            (Some(mutable), Some(ty)) if asks_for_the_item => {
                TExpr { ty, span, kind: TExprKind::Borrow { place: place(cur), mutable } }
            }
            _ => read(cur, cur_ty, span),
        }
    }

    fn run(
        &mut self,
        input: Input,
        steps: &[Prepared],
        elems: &[ElemTy],
        item: ElemTy,
        terminal: &Terminal,
        span: Span,
        out: &mut Vec<TStmt>,
    ) -> Result<(), ()> {
        let boundary = steps.iter().position(|step| matches!(step, Prepared::Rev | Prepared::FlatMap { .. }));
        if let Some(at) = boundary {
            let here = elems[at];
            let mid = self.mint(Ty::Vec { elem: here }, true, span);
            out.push(TStmt::Let { local: mid, init: Some(vec_new(here, span)) });
            let forward = Terminal::Collect { out: mid };
            self.run(input, &steps[..at], &elems[..=at], here, &forward, span, out)?;
            let next = match &steps[at] {
                // `rev` reverses the sequence it materialised.
                Prepared::Rev => Input::Vec { local: self.reverse(mid, here, span, out), elem: here },
                // `flat_map` gathers every sequence the closure answered into one
                // vector: the materialised sequence is walked, and each item's
                // answer is appended to the flat vector — `VecExtend`'s own arm
                // takes the answer's buffer over and empties it, so an element that
                // owns storage moves into the flat vector rather than being copied
                // out of a sequence that still frees it.
                Prepared::FlatMap { f, f_ty, inner } => {
                    let flat = self.mint(Ty::Vec { elem: *inner }, true, span);
                    out.push(TStmt::Let { local: flat, init: Some(vec_new(*inner, span)) });
                    let var = self.mint(here.ty(self.store), false, span);
                    let arg = self.closure_item(*f_ty, var, here.ty(self.store), span);
                    let answer_ty = self
                        .callable_sig(*f_ty)
                        .map(|sig| sig.ret)
                        .unwrap_or(Ty::Vec { elem: *inner });
                    let called = call(read(*f, *f_ty, span), arg, answer_ty, span);
                    let borrowed_set = match self.representative(answer_ty) {
                        Ty::Ref { def, .. }
                            if matches!(self.res.builtin_kind(def), Some((busty_store::BuiltinKind::BTreeSet, _))) =>
                        {
                            Some(def)
                        }
                        _ => None,
                    };
                    let body = if let Some(def) = borrowed_set {
                        let set_local = self.mint(answer_ty, false, span);
                        let elem_ty = inner.ty(self.store);
                        let elem_var = self.mint(elem_ty, false, span);
                        let push = TExpr {
                            ty: Ty::Unit,
                            span,
                            kind: TExprKind::VecPush {
                                base: TPlace { local: flat, projections: Vec::new() },
                                value: Box::new(read(elem_var, elem_ty, span)),
                            },
                        };
                        let walk = TExpr {
                            ty: Ty::Unit,
                            span,
                            kind: TExprKind::ForBTreeSet {
                                label: None,
                                var: elem_var,
                                set: Box::new(TExpr {
                                    ty: Ty::Adt(def),
                                    span,
                                    kind: TExprKind::BTreeSetIter {
                                        set: TPlace { local: set_local, projections: vec![TProjection::Deref] },
                                        set_ty: Ty::Adt(def),
                                    },
                                }),
                                body: TBlock { stmts: vec![TStmt::Expr(push)], tail: None, ty: Ty::Unit, diverges: false },
                            },
                        };
                        TBlock {
                            stmts: vec![TStmt::Let { local: set_local, init: Some(called) }, TStmt::Expr(walk)],
                            tail: None,
                            ty: Ty::Unit,
                            diverges: false,
                        }
                    } else {
                        TBlock {
                            stmts: vec![TStmt::Expr(TExpr {
                                ty: Ty::Unit,
                                span,
                                kind: TExprKind::VecExtend { base: TPlace { local: flat, projections: Vec::new() }, other: Box::new(called) },
                            })],
                            tail: None,
                            ty: Ty::Unit,
                            diverges: false,
                        }
                    };
                    out.push(TStmt::Expr(TExpr {
                        ty: Ty::Unit,
                        span,
                        kind: TExprKind::ForVec { label: None, var, vec: Box::new(read(mid, Ty::Vec { elem: here }, span)), body },
                    }));
                    self.locals[mid as usize].moved = true;
                    Input::Vec { local: flat, elem: *inner }
                }
                _ => unreachable!("the boundary is a `rev` or a `flat_map`"),
            };
            return self.run(next, &steps[at + 1..], &elems[at + 1..], item, terminal, span, out);
        }
        // `flatten` is the other boundary: the item before it is a sequence, so the
        // chain up to here is collected into a vector of those sequences and walked
        // by a nested loop into the flattened one, which the rest of the chain then
        // reads. It is a step and not an instruction inside the loop because the
        // element a `flatten` hands is the item the *next* step reads, and a nested
        // body would have to hold every step above it — the vector boundary is the
        // shape `rev` already chose, and the two are the only two.
        if let Some(at) = steps.iter().position(|step| matches!(step, Prepared::Flatten { .. })) {
            let Prepared::Flatten { to } = steps[at] else { unreachable!("guarded above") };
            let here = elems[at];
            let mid = self.mint(Ty::Vec { elem: here }, true, span);
            out.push(TStmt::Let { local: mid, init: Some(vec_new(here, span)) });
            let forward = Terminal::Collect { out: mid };
            self.run(input, &steps[..at], &elems[..=at], here, &forward, span, out)?;
            let flat = self.mint(Ty::Vec { elem: to }, true, span);
            out.push(TStmt::Let { local: flat, init: Some(vec_new(to, span)) });
            self.flatten_into(mid, here, flat, to, span, out)?;
            let next = Input::Vec { local: flat, elem: to };
            return self.run(next, &steps[at + 1..], &elems[at + 1..], item, terminal, span, out);
        }
        self.emit_loop(&input, steps, elems, item, terminal, span, out)
    }

    /// The nested loop a `flatten` lowers to: every inner sequence in `outer`,
    /// every element of it, pushed into `flat`.
    ///
    /// An owned inner sequence (`vec::IntoIter<Vec<T>>`) moves its elements out of
    /// the loop that walks it, exactly as `for x in inner` does; a borrowed one
    /// (`&Vec<T>`) hands `&T` through the slice the for head builds, so the
    /// flattened vector holds the addresses the source holds.
    fn flatten_into(&mut self, outer: LocalId, outer_elem: ElemTy, flat: LocalId, to: ElemTy, span: Span, out: &mut Vec<TStmt>) -> Result<(), ()> {
        let Some((row, borrowed)) = self.flatten_inner(outer_elem) else {
            refusal(self.diags, span, "a `flatten` whose item is not a sequence");
            return Err(());
        };
        let Some(Ty::Vec { elem }) = self.store.pointee_of(row) else {
            refusal(self.diags, span, "a `flatten` whose inner sequence did not settle");
            return Err(());
        };
        let inner_vec_ty = Ty::Vec { elem };
        // The outer loop's binding is the inner sequence itself: the value for an
        // owned one, the reference a borrowed walk holds for `&Vec<T>`.
        let var_ty = outer_elem.ty(self.store);
        let var = self.mint(var_ty, false, span);
        let item_ty = to.ty(self.store);
        let element = self.mint(item_ty, false, span);
        let push = TStmt::Expr(TExpr {
            ty: Ty::Unit,
            span,
            kind: TExprKind::VecPush { base: place(flat), value: Box::new(read(element, item_ty, span)) },
        });
        let body = TBlock { stmts: vec![push], tail: None, ty: Ty::Unit, diverges: false };
        let inner = if borrowed {
            // `&Vec<T>`: the for head's own coercion, which is the one place that
            // knows a borrowed vector is walked as its slice.
            let slice = self.coerce(span, Ty::Slice { elem, mutable: false, raw: false }, read(var, var_ty, span))?;
            TExpr {
                ty: Ty::Unit,
                span,
                kind: TExprKind::ForSlice { label: None, var: element, slice: Box::new(slice), by_ref: true, body },
            }
        } else {
            TExpr {
                ty: Ty::Unit,
                span,
                kind: TExprKind::ForVec { label: None, var: element, vec: Box::new(read(var, inner_vec_ty, span)), body },
            }
        };
        // The loop owns the buffer it walks, exactly as the `for x in v` over a
        // vector does, so the binding it was collected into must not release it
        // again at the end of the block.
        let outer_ty = Ty::Vec { elem: outer_elem };
        self.locals[outer as usize].moved = true;
        let body = TBlock { stmts: vec![TStmt::Expr(inner)], tail: None, ty: Ty::Unit, diverges: false };
        out.push(TStmt::Expr(TExpr {
            ty: Ty::Unit,
            span,
            kind: TExprKind::ForVec { label: None, var, vec: Box::new(read(outer, outer_ty, span)), body },
        }));
        Ok(())
    }

    /// The one loop of a stage: the source's turn, the steps inline in its body, and
    /// the consumer's statement at the end of that body.
    #[allow(clippy::too_many_arguments)]
    fn emit_loop(
        &mut self,
        input: &Input,
        steps: &[Prepared],
        elems: &[ElemTy],
        item: ElemTy,
        terminal: &Terminal,
        span: Span,
        out: &mut Vec<TStmt>,
    ) -> Result<(), ()> {
        let first = elems.first().copied().unwrap_or(item);
        let var = self.mint(first.ty(self.store), false, span);
        let mut body: Vec<TStmt> = Vec::new();
        // A `take` stops the loop *before* the steps upstream of it run for another
        // item: rustc's `Take::next` asks whether there is room and returns `None`
        // without pulling the sequence, so no closure above it runs one extra time.
        for step in steps {
            if let Prepared::Take { n, count } = step {
                let spent = compare(BinOp::Ge, read(*count, usize_ty(), span), read(*n, usize_ty(), span), span);
                body.push(if_stmt(
                    spent,
                    TBlock {
                        stmts: vec![TStmt::Expr(diverging(TExprKind::Break { label: None }, span))],
                        tail: None,
                        ty: Ty::Unit,
                        diverges: true,
                    },
                    false,
                    span,
                ));
            }
        }
        let mut cur = var;
        let mut cur_ty = first.ty(self.store);
        for (step, next) in steps.iter().zip(elems.iter().skip(1)) {
            match step {
                Prepared::Map { f, f_ty, by_ref, .. } => {
                    // A closure answering a reference is copied through it
                    // into the element (see `push_step`): the call keeps the
                    // reference as its answer and this step dereferences it. A
                    // step whose element *is* the reference — `|s| s.as_os_str()`
                    // over a `Vec<OsString>` — carries none, and dereferencing
                    // there would read the pointee as a second owner of text the
                    // sequence still names.
                    let ret_ty = self.callable_sig(*f_ty).map(|sig| sig.ret).unwrap_or_else(|| next.ty(self.store));
                    let called = if by_ref.is_some() && matches!(self.representative(ret_ty), Ty::Ref { .. } | Ty::PrimRef { .. }) {
                        TExpr { ty: next.ty(self.store), span, kind: TExprKind::Deref(Box::new(call(read(*f, *f_ty, span), self.closure_item(*f_ty, cur, cur_ty, span), ret_ty, span))) }
                    } else {
                        call(read(*f, *f_ty, span), self.closure_item(*f_ty, cur, cur_ty, span), next.ty(self.store), span)
                    };
                    let y = self.mint(next.ty(self.store), false, span);
                    body.push(TStmt::Let { local: y, init: Some(called) });
                    cur = y;
                    cur_ty = next.ty(self.store);
                }
                Prepared::SkipWhile { f, f_ty, stopped } => {
                    let arg = self.closure_item(*f_ty, cur, cur_ty, span);
                    let cond = call(read(*f, *f_ty, span), arg, Ty::Bool, span);
                    let inner = TBlock {
                        stmts: vec![
                            if_stmt(
                                cond,
                                TBlock {
                                    stmts: vec![TStmt::Expr(diverging(TExprKind::Continue { label: None }, span))],
                                    tail: None,
                                    ty: Ty::Unit,
                                    diverges: true,
                                },
                                false,
                                span,
                            ),
                            assign(*stopped, flag(true, span), span),
                        ],
                        tail: None,
                        ty: Ty::Unit,
                        diverges: false,
                    };
                    body.push(if_stmt(read(*stopped, Ty::Bool, span), inner, true, span));
                }
                Prepared::Filter { f, f_ty } => {
                    // `if !f(x) { continue; }` — written as an `if` whose *else*
                    // continues, so the build's negation of a closure's `bool` is
                    // never a second construct.
                    let arg = self.closure_item(*f_ty, cur, cur_ty, span);
                    let cond = call(read(*f, *f_ty, span), arg, Ty::Bool, span);
                    body.push(if_stmt(
                        cond,
                        TBlock {
                            stmts: vec![TStmt::Expr(diverging(TExprKind::Continue { label: None }, span))],
                            tail: None,
                            ty: Ty::Unit,
                            diverges: true,
                        },
                        true,
                        span,
                    ));
                }
                // `filter_map`: one call, and its answer decides both whether the
                // item survives and what it becomes. `let Some(y) = f(x) else {
                // continue; }` is the shape `while let Some(item) = it.next()`
                // already lowers — a payload taken out of the option by the
                // pattern, so the option's own scope releases nothing.
                Prepared::FilterMap { f, f_ty, to } => {
                    // The option the closure answers, named the way the checker
                    // names it: `Option<&T>` is the niche'd `Ty::OptRef`, so the
                    // call is not typed `{ i1, ptr }` over a word that is a bare
                    // reference. `option_of` is that reading — the same one every
                    // consumer that answers an option uses.
                    let (opt, _) = self.option_of(*to);
                    let called = call(read(*f, *f_ty, span), self.closure_item(*f_ty, cur, cur_ty, span), opt, span);
                    let y = self.mint(to.ty(self.store), false, span);
                    body.push(TStmt::LetPat {
                        pattern: TPat::OptionSome { local: y, by_ref: false, binds: true },
                        init: called,
                        otherwise: Some(diverging(TExprKind::Continue { label: None }, span)),
                    });
                    cur = y;
                    cur_ty = to.ty(self.store);
                }
                // `take` was already asked whether there is room, at the head of
                // the body: all it does here is count the item it let through.
                Prepared::Take { count, .. } => {
                    body.push(assign(*count, add(read(*count, usize_ty(), span), int(1, usize_ty(), span), span), span));
                }
                Prepared::Skip { n, count } => {
                    body.push(assign(*count, add(read(*count, usize_ty(), span), int(1, usize_ty(), span), span), span));
                    let within = compare(BinOp::Le, read(*count, usize_ty(), span), read(*n, usize_ty(), span), span);
                    body.push(if_stmt(
                        within,
                        TBlock {
                            stmts: vec![TStmt::Expr(diverging(TExprKind::Continue { label: None }, span))],
                            tail: None,
                            ty: Ty::Unit,
                            diverges: true,
                        },
                        false,
                        span,
                    ));
                }
                // The pair is built where the item is: `(index, item)`, with the
                // index taken before it is stepped, which is `enumerate`'s order.
                Prepared::Enumerate { count } => {
                    // The pair is built before the counter is stepped: `index` is a
                    // place, so reading it after the assignment would pair the item
                    // with the *next* index and number the items from one.
                    let index = read(*count, usize_ty(), span);
                    let pair = TExpr { ty: next.ty(self.store), span, kind: TExprKind::Tuple(vec![index.clone(), read(cur, cur_ty, span)]) };
                    let y = self.mint(next.ty(self.store), false, span);
                    body.push(TStmt::Let { local: y, init: Some(pair) });
                    body.push(assign(*count, add(index, int(1, usize_ty(), span), span), span));
                    cur = y;
                    cur_ty = next.ty(self.store);
                }
                Prepared::Rev => unreachable!("`run` splits the chain at every `rev`"),
                // A fused chain is the chain: the loop already stops at the end and
                // never resumes, which is the whole promise `Fuse` makes.
                Prepared::Fuse => {}
                // A `flat_map` is a boundary: `run` materialises the chain up to it
                // and continues over the vector it gathered, so no loop body ever
                // walks one.
                Prepared::FlatMap { .. } => unreachable!("a `flat_map` is a materialisation boundary"),
                Prepared::Copied { to } => {
                    // rustc's `&T` item read through to the `T` behind it.
                    let behind = TExpr { ty: to.ty(self.store), span, kind: TExprKind::Deref(Box::new(read(cur, cur_ty, span))) };
                    let y = self.mint(to.ty(self.store), false, span);
                    body.push(TStmt::Let { local: y, init: Some(behind) });
                    cur = y;
                    cur_ty = to.ty(self.store);
                }
                Prepared::Zip { vec, elem: held, index } => {
                    // Both sides are pulled one item per turn, and the loop stops
                    // when the shorter one runs out — read here as the second
                    // vector's length, because the first is what the loop walks.
                    let held_ty = Ty::Vec { elem: *held };
                    let len = TExpr {
                        ty: usize_ty(),
                        span,
                        kind: TExprKind::Len(Box::new(read(*vec, held_ty, span))),
                    };
                    let spent = compare(BinOp::Ge, read(*index, usize_ty(), span), len, span);
                    body.push(if_stmt(
                        spent,
                        TBlock {
                            stmts: vec![TStmt::Expr(diverging(TExprKind::Break { label: None }, span))],
                            tail: None,
                            ty: Ty::Unit,
                            diverges: true,
                        },
                        false,
                        span,
                    ));
                    let right = TExpr {
                        ty: held.ty(self.store),
                        span,
                        kind: TExprKind::Index { base: place(*vec), index: Box::new(read(*index, usize_ty(), span)), member: None },
                    };
                    let pair = TExpr {
                        ty: next.ty(self.store),
                        span,
                        kind: TExprKind::Tuple(vec![read(cur, cur_ty, span), right]),
                    };
                    let y = self.mint(next.ty(self.store), false, span);
                    body.push(TStmt::Let { local: y, init: Some(pair) });
                    body.push(assign(*index, add(read(*index, usize_ty(), span), int(1, usize_ty(), span), span), span));
                    cur = y;
                    cur_ty = next.ty(self.store);
                }
                // `flatten` is materialised in `run` before any loop is emitted:
                // the item it hands is the one the next step reads, so the loop that
                // walks it is the next stage's.
                Prepared::Flatten { .. } => unreachable!("a flatten step is materialised before a loop is emitted"),
            }
        }
        let value = read(cur, cur_ty, span);
        match terminal {
            Terminal::Collect { out: target } => {
                body.push(TStmt::Expr(TExpr {
                    ty: Ty::Unit,
                    span,
                    kind: TExprKind::VecPush { base: place(*target), value: Box::new(value) },
                }));
            }
            Terminal::CollectSet { out: target } => {
                let set_ty = self.locals[*target as usize].ty;
                let Some(elem) = self.hashset_collect_elem(set_ty) else {
                    refusal(self.diags, span, "a HashSet collect with no element");
                    return Err(());
                };
                let value = if self.text_hash_key(elem) { self.display_key_string(value, span)? } else { value };
                body.push(TStmt::Expr(TExpr {
                    ty: Ty::Bool,
                    span,
                    kind: TExprKind::HashSetInsert { set: place(*target), set_ty, elem: Box::new(value) },
                }));
            }
            // `collect::<String>()` appends the scalar: the same buffer growth a
            // `s.push(c)` makes, one character at a time. A `&char` item is read
            // through, which is the copy alloc's `FromIterator<&char>` makes.
            Terminal::CollectString { out: target } => {
                let scalar = match cur_ty.is_reference() {
                    true => TExpr { ty: Ty::Char, span, kind: TExprKind::Deref(Box::new(value)) },
                    false => value,
                };
                body.push(TStmt::Expr(TExpr {
                    ty: Ty::Unit,
                    span,
                    kind: TExprKind::StringPushChar { base: place(*target), value: Box::new(scalar) },
                }));
            }
            Terminal::CollectResult {
                out,
                result,
                failed,
                result_def,
                result_inst,
                result_ty,
                ok,
                err,
                ok_slot,
                err_slot,
                ok_tag,
                err_tag,
                item_ok_ty,
                err_ty,
                ..
            } => {
                let tag = TExpr {
                    ty: Ty::Int(IntTy::I32),
                    span,
                    kind: TExprKind::Discriminant { value: Box::new(read(cur, cur_ty, span)) },
                };
                let is_err = compare(BinOp::Eq, tag, int(*err as i128, Ty::Int(IntTy::I32), span), span);
                let err_local = self.mint(*err_ty, false, span);
                let err_value = TExpr {
                    ty: *result_ty,
                    span,
                    kind: TExprKind::Struct {
                        def: *result_def,
                        inst: result_inst.clone(),
                        variant: Some(*err),
                        fields: vec![read(err_local, *err_ty, span)],
                    },
                };
                let unreachable = || {
                    diverging(
                        TExprKind::Panic { message: "unreachable: a Result item is neither Ok nor Err".to_owned() },
                        span,
                    )
                };
                let err_block = TBlock {
                    stmts: vec![
                        TStmt::LetPat {
                            pattern: TPat::Variant {
                                variant: *err,
                                bindings: vec![(*err_slot, err_local, false)],
                                nested: Vec::new(),
                                tagged: true,
                                tag: *err_tag,
                            },
                            init: read(cur, cur_ty, span),
                            otherwise: Some(unreachable()),
                        },
                        assign(*result, err_value, span),
                        assign(*failed, flag(true, span), span),
                        TStmt::Expr(diverging(TExprKind::Break { label: None }, span)),
                    ],
                    tail: None,
                    ty: Ty::Unit,
                    diverges: false,
                };
                body.push(if_stmt(is_err, err_block, false, span));
                let ok_local = self.mint(*item_ok_ty, false, span);
                body.push(TStmt::LetPat {
                    pattern: TPat::Variant {
                        variant: *ok,
                        bindings: vec![(*ok_slot, ok_local, false)],
                        nested: Vec::new(),
                        tagged: true,
                        tag: *ok_tag,
                    },
                    init: read(cur, cur_ty, span),
                    otherwise: Some(unreachable()),
                });
                body.push(TStmt::Expr(TExpr {
                    ty: Ty::Unit,
                    span,
                    kind: TExprKind::VecPush { base: place(*out), value: Box::new(read(ok_local, *item_ok_ty, span)) },
                }));
            }
            Terminal::Partition { left, right, f, f_ty } => {
                let arg = self.closure_item(*f_ty, cur, cur_ty, span);
                let hit = call(read(*f, *f_ty, span), arg, Ty::Bool, span);
                let then = TBlock {
                    stmts: vec![TStmt::Expr(TExpr {
                        ty: Ty::Unit,
                        span,
                        kind: TExprKind::VecPush { base: place(*left), value: Box::new(value.clone()) },
                    })],
                    tail: None,
                    ty: Ty::Unit,
                    diverges: false,
                };
                let otherwise = TExpr {
                    ty: Ty::Unit,
                    span,
                    kind: TExprKind::Block(TBlock {
                        stmts: vec![TStmt::Expr(TExpr {
                            ty: Ty::Unit,
                            span,
                            kind: TExprKind::VecPush { base: place(*right), value: Box::new(value) },
                        })],
                        tail: None,
                        ty: Ty::Unit,
                        diverges: false,
                    }),
                };
                body.push(TStmt::Expr(TExpr {
                    ty: Ty::Unit,
                    span,
                    kind: TExprKind::If { cond: Box::new(hit), then, otherwise: Some(Box::new(otherwise)) },
                }));
            }
            Terminal::Unzip { left, right, first_ty, second_ty } => {
                let local = self.mint(cur_ty, false, span);
                body.push(TStmt::Let { local, init: Some(value) });
                let first = TExpr {
                    ty: *first_ty,
                    span,
                    kind: TExprKind::Read { place: TPlace { local, projections: vec![TProjection::Field(0)] } },
                };
                let second = TExpr {
                    ty: *second_ty,
                    span,
                    kind: TExprKind::Read { place: TPlace { local, projections: vec![TProjection::Field(1)] } },
                };
                body.push(TStmt::Expr(TExpr {
                    ty: Ty::Unit,
                    span,
                    kind: TExprKind::VecPush { base: place(*left), value: Box::new(first) },
                }));
                body.push(TStmt::Expr(TExpr {
                    ty: Ty::Unit,
                    span,
                    kind: TExprKind::VecPush { base: place(*right), value: Box::new(second) },
                }));
            }
            Terminal::Count { n } => {
                body.push(assign(*n, add(read(*n, usize_ty(), span), int(1, usize_ty(), span), span), span));
            }
            Terminal::Sum { acc } => {
                // `iter().sum()` adds the values behind the items, which is rustc's
                // `Sum<&i64>`: adding the address would print a number that is a
                // place in this process's memory.
                let acc_ty = self.locals[*acc as usize].ty;
                let summed = match cur_ty.is_reference() {
                    true => TExpr { ty: acc_ty, span, kind: TExprKind::Deref(Box::new(value)) },
                    false => value,
                };
                let sum = add(read(*acc, acc_ty, span), summed, span);
                body.push(assign(*acc, sum, span));
            }
            Terminal::Product { acc } => {
                // The same dereference `sum` makes: rustc's `Product<&i64>` reads
                // the number behind the address, and multiplying the address
                // would answer a place in this process's memory.
                let acc_ty = self.locals[*acc as usize].ty;
                let multiplied = match cur_ty.is_reference() {
                    true => TExpr { ty: acc_ty, span, kind: TExprKind::Deref(Box::new(value)) },
                    false => value,
                };
                let product = mul(read(*acc, acc_ty, span), multiplied, span);
                body.push(assign(*acc, product, span));
            }
            // `max`/`min`: one item per turn against the best so far. `max`
            // replaces on an *equal* too, because rustc's `max` answers the last
            // of a tied group while its `min` answers the first — the tie is the
            // one place a hand-written loop quietly differs from rustc, and it is
            // decided here by which comparison replaces the accumulator.
            Terminal::Best { best, seen, later_wins, .. } => {
                let best_ty = self.locals[*best as usize].ty;
                // The comparison reads through every address between the item and
                // the value: a chain over a borrowed sequence hands the element's
                // address and a `Vec<&u32>` hands the address of a reference, and
                // comparing the addresses would order the elements by where they
                // sit in memory rather than by what they hold.
                let op = match later_wins { true => BinOp::Ge, false => BinOp::Lt };
                let current = value.clone();
                let held = read(*best, best_ty, span);
                // Text — `&str`, a `String`, a `&String` — is ordered by its
                // bytes, and only the checker's text comparison says so: a bare
                // `<` over a two-word view compares the addresses in it, which
                // orders a `Vec<&str>` by where its strings live. Everything else
                // is ordered as the value behind the addresses the chain hands.
                let better = match (self.text_view(span, current.clone()), self.text_view(span, held.clone())) {
                    (Some(here), Some(there)) => {
                        let (ty, kind) = self.text_comparison(op, here, there, span);
                        TExpr { ty, span, kind }
                    }
                    _ => {
                        let (here, ordered) = self.behind_references(current, cur_ty);
                        let (there, _) = self.behind_references(held, best_ty);
                        // A `&&str` — the item of a chain over a `Vec<&str>` — is
                        // text one address down, which `text_view` does not read
                        // and a bare `<` over the view would order by address.
                        match ordered.is_text() {
                            true => {
                                let (ty, kind) = self.text_comparison(op, here, there, span);
                                TExpr { ty, span, kind }
                            }
                            false => compare(op, here, there, span),
                        }
                    }
                };
                let replace = TBlock { stmts: vec![assign(*best, value.clone(), span)], tail: None, ty: Ty::Unit, diverges: false };
                let first = TBlock {
                    stmts: vec![assign(*best, value, span), assign(*seen, flag(true, span), span)],
                    tail: None,
                    ty: Ty::Unit,
                    diverges: false,
                };
                body.push(if_stmt(
                    read(*seen, Ty::Bool, span),
                    TBlock { stmts: vec![if_stmt(better, replace, false, span)], tail: None, ty: Ty::Unit, diverges: false },
                    false,
                    span,
                ));
                body.push(if_stmt(read(*seen, Ty::Bool, span), first, true, span));
            }
            Terminal::BestByKey { best, best_key, seen, f, f_ty, key, later_wins, .. } => {
                let arg = self.closure_item(*f_ty, cur, cur_ty, span);
                let key_value = call(read(*f, *f_ty, span), arg, *key, span);
                let op = match later_wins { true => BinOp::Ge, false => BinOp::Lt };
                let held = read(*best_key, *key, span);
                let better = match (self.text_view(span, key_value.clone()), self.text_view(span, held.clone())) {
                    (Some(here), Some(there)) => {
                        let (ty, kind) = self.text_comparison(op, here, there, span);
                        TExpr { ty, span, kind }
                    }
                    _ => {
                        let (here, ordered) = self.behind_references(key_value.clone(), *key);
                        let (there, _) = self.behind_references(held, *key);
                        match ordered.is_text() {
                            true => {
                                let (ty, kind) = self.text_comparison(op, here, there, span);
                                TExpr { ty, span, kind }
                            }
                            false => compare(op, here, there, span),
                        }
                    }
                };
                let replace = TBlock {
                    stmts: vec![assign(*best, value.clone(), span), assign(*best_key, key_value.clone(), span)],
                    tail: None,
                    ty: Ty::Unit,
                    diverges: false,
                };
                let first = TBlock {
                    stmts: vec![
                        assign(*best, value.clone(), span),
                        assign(*best_key, key_value, span),
                        assign(*seen, flag(true, span), span),
                    ],
                    tail: None,
                    ty: Ty::Unit,
                    diverges: false,
                };
                body.push(if_stmt(
                    read(*seen, Ty::Bool, span),
                    TBlock { stmts: vec![if_stmt(better, replace, false, span)], tail: None, ty: Ty::Unit, diverges: false },
                    false,
                    span,
                ));
                body.push(if_stmt(read(*seen, Ty::Bool, span), first, true, span));
            }
            Terminal::ForEach { f, f_ty } => {
                let arg = self.closure_item(*f_ty, cur, cur_ty, span);
                body.push(TStmt::Expr(call(read(*f, *f_ty, span), arg, Ty::Unit, span)));
            }
            Terminal::Last { r } => {
                body.push(assign(*r, self.some_of(value, item, span), span));
            }
            Terminal::Next { r } => {
                body.push(assign(*r, self.some_of(value, item, span), span));
                body.push(TStmt::Expr(diverging(TExprKind::Break { label: None }, span)));
            }
            Terminal::Find { r, f, f_ty } => {
                let arg = self.closure_item(*f_ty, cur, cur_ty, span);
                let hit = call(read(*f, *f_ty, span), arg, Ty::Bool, span);
                body.push(if_stmt(
                    hit,
                    TBlock {
                        stmts: vec![
                            assign(*r, self.some_of(value, item, span), span),
                            TStmt::Expr(diverging(TExprKind::Break { label: None }, span)),
                        ],
                        tail: None,
                        ty: Ty::Unit,
                        diverges: false,
                    },
                    false,
                    span,
                ));
            }
            // `find_map`: the closure's `Some` is the answer itself, so the walk ends
            // where `filter_map` would hand its item on and `find` would wrap one —
            // the payload goes back into the option the block's answer starts at.
            // `let Some(y) = f(x) else { continue }` is the shape `filter_map` and
            // `while let Some(item) = it.next()` already lower.
            Terminal::FindMap { r, f, f_ty, to } => {
                let (option, _) = self.option_of(*to);
                let called = call(read(*f, *f_ty, span), self.closure_item(*f_ty, cur, cur_ty, span), option, span);
                let y = self.mint(to.ty(self.store), false, span);
                body.push(TStmt::LetPat {
                    pattern: TPat::OptionSome { local: y, by_ref: false, binds: true },
                    init: called,
                    otherwise: Some(diverging(TExprKind::Continue { label: None }, span)),
                });
                body.push(assign(*r, self.some_of(read(y, to.ty(self.store), span), *to, span), span));
                body.push(TStmt::Expr(diverging(TExprKind::Break { label: None }, span)));
            }
            // `fold`: the accumulator is stepped by the closure, which rustc hands
            // the accumulator and the item in that order.
            Terminal::Fold { acc, f, f_ty } => {
                let acc_ty = self.locals[*acc as usize].ty;
                let stepped = call2(read(*f, *f_ty, span), read(*acc, acc_ty, span), value, acc_ty, span);
                body.push(assign(*acc, stepped, span));
            }
            // `try_fold`: the closure answers the `Option<B>` the block's answer
            // starts at. A `None` ends the walk with that answer; a `Some` steps
            // the accumulator and keeps the option the block returns.
            Terminal::TryFold { acc, r, f, f_ty, out } => {
                let acc_ty = self.locals[*acc as usize].ty;
                let option_ty = self.locals[*r as usize].ty;
                let stepped = call2(read(*f, *f_ty, span), read(*acc, acc_ty, span), value, option_ty, span);
                let next = self.mint(acc_ty, false, span);
                let none = TExpr { ty: option_ty, span, kind: TExprKind::None { elem: *out } };
                let otherwise = TExpr {
                    ty: Ty::Never,
                    span,
                    kind: TExprKind::Block(TBlock {
                        stmts: vec![
                            assign(*r, none, span),
                            TStmt::Expr(diverging(TExprKind::Break { label: None }, span)),
                        ],
                        tail: None,
                        ty: Ty::Never,
                        diverges: true,
                    }),
                };
                body.push(TStmt::LetPat {
                    pattern: TPat::OptionSome { local: next, by_ref: false, binds: true },
                    init: stepped,
                    otherwise: Some(otherwise),
                });
                body.push(assign(*acc, read(next, acc_ty, span), span));
                body.push(assign(*r, self.some_of(read(*acc, acc_ty, span), *out, span), span));
            }
            // `any`/`all`: the answer is only ever turned over, and the loop stops
            // the first time it is.
            Terminal::Any { r, f, f_ty } => {
                let arg = self.closure_item(*f_ty, cur, cur_ty, span);
                let hit = call(read(*f, *f_ty, span), arg, Ty::Bool, span);
                body.push(if_stmt(
                    hit,
                    TBlock {
                        stmts: vec![assign(*r, flag(true, span), span), TStmt::Expr(diverging(TExprKind::Break { label: None }, span))],
                        tail: None,
                        ty: Ty::Unit,
                        diverges: false,
                    },
                    false,
                    span,
                ));
            }
            Terminal::All { r, f, f_ty } => {
                // Written as `if hit { } else { r = false; break }` so the build's
                // negation of a closure's `bool` is never a second construct.
                let arg = self.closure_item(*f_ty, cur, cur_ty, span);
                let hit = call(read(*f, *f_ty, span), arg, Ty::Bool, span);
                body.push(if_stmt(
                    hit,
                    TBlock {
                        stmts: vec![assign(*r, flag(false, span), span), TStmt::Expr(diverging(TExprKind::Break { label: None }, span))],
                        tail: None,
                        ty: Ty::Unit,
                        diverges: false,
                    },
                    true,
                    span,
                ));
            }
            // `position`: the counter is stepped after the test, so the item that
            // matched answers with the number of items before it — and a `filter`
            // above it counts only what it let through.
            Terminal::Position { r, f, f_ty, count, last } => {
                let arg = self.closure_item(*f_ty, cur, cur_ty, span);
                let hit = call(read(*f, *f_ty, span), arg, Ty::Bool, span);
                let at = some(read(*count, usize_ty(), span), ElemTy::Int(IntTy::Usize), span);
                let mut stmts = vec![assign(*r, at, span)];
                if !*last {
                    stmts.push(TStmt::Expr(diverging(TExprKind::Break { label: None }, span)));
                }
                body.push(if_stmt(
                    hit,
                    TBlock { stmts, tail: None, ty: Ty::Unit, diverges: false },
                    false,
                    span,
                ));
                body.push(assign(*count, add(read(*count, usize_ty(), span), int(1, usize_ty(), span), span), span));
            }
        }
        let block = TBlock { stmts: body, tail: None, ty: Ty::Unit, diverges: false };
        let kind = match input {
            Input::Source(Source::Slice { value, elem, .. }) => {
                // An element that owns a buffer is handed on as its address, the
                // same shape `for x in &v` binds: the loop reads the value where
                // the sequence holds it rather than copying it out. The slice
                // keeps the sequence's own element, so the stride a `getelementptr`
                // walks is unchanged.
                let by_ref = *elem != first;
                TExprKind::ForSlice { label: None, var, slice: Box::new(value.clone()), by_ref, body: block }
            }
            Input::Source(Source::Vec { value, .. }) => {
                TExprKind::ForVec { label: None, var, vec: Box::new(value.clone()), body: block }
            }
            Input::Source(Source::Array { value, .. }) => {
                TExprKind::ForArray { label: None, var, array: Box::new(value.clone()), body: block }
            }
            // A text iterator owns its cursor, so the loop is the one
            // `while let Some(item) = it.next() {}` builds: the iterator bound
            // once before the loop and stepped in the condition, a `Some` bind
            // that breaks on `None`. Both forms are already here — no MIR or
            // codegen kind is added for this source.
            // A projection's walk needs `next` resolved from the trait's
            // **declaration** — `<I as IntoIterator>::IntoIter` has no `def` to
            // resolve one from — which is a carried call this format does not write
            // yet. Refused by name rather than lowered to a call this build would
            // have to guess the target of.
            // A projection's walk steps the **trait's declared** `next`: there is no
            // `def` to resolve one from, so the step is a `BoundCall` and the
            // instantiation the body is finally compiled at is what names the impl.
            // Which `next` this is depends on the adapter above — `for_each` takes
            // one, `count` none — so the step is the method the call reached.
            Input::Source(Source::Projection { value, elem, trait_def, slot, method }) => {
                let it = self.mint(value.ty, true, span);
                out.push(TStmt::Let { local: it, init: Some(value.clone()) });
                let option = self.option_of_element(*elem);
                let declared = FnSig { unsafety: false, params: method.params.clone(), ret: method.ret };
                let sig = self.store.intern_fn_ptr(declared);
                let recv = read(it, value.ty, span);
                let step = TStmt::LetPat {
                    pattern: TPat::OptionSome { local: var, by_ref: false, binds: true },
                    init: TExpr {
                        ty: option,
                        span,
                        kind: TExprKind::BoundCall {
                            receiver: Box::new(recv),
                            trait_def: *trait_def,
                            slot: *slot,
                            sig,
                            args: Vec::new(),
                        },
                    },
                    otherwise: Some(diverging(TExprKind::Break { label: None }, span)),
                };
                let mut stmts = vec![step];
                stmts.extend(block.stmts);
                TExprKind::Loop { label: None, body: TBlock { stmts, tail: block.tail, ty: Ty::Unit, diverges: false } }
            }
            Input::Source(Source::Cursor { value, def, .. }) => {
                let it = self.mint(value.ty, true, span);
                out.push(TStmt::Let { local: it, init: Some(value.clone()) });
                let Lookup::Found(method, inst) = self.applicable_method(Ty::Adt(*def), "next", span, true) else {
                    refusal(self.diags, span, "a text iterator whose `next` this build cannot name");
                    return Err(());
                };
                let sig = self.shape_of_sig(&method.sig, &inst);
                let Some(param) = sig.params.first().copied() else {
                    refusal(self.diags, span, "a text iterator whose `next` takes no receiver");
                    return Err(());
                };
                let held = self.representative(value.ty);
                let recv = match held {
                    Ty::Ref { .. } | Ty::RefTo { .. } | Ty::AppRef { .. } => {
                        TExpr { ty: held, span, kind: TExprKind::Read { place: place(it) } }
                    }
                    _ => TExpr { ty: param, span, kind: TExprKind::Borrow { place: place(it), mutable: true } },
                };
                let step = TStmt::LetPat {
                    pattern: TPat::OptionSome { local: var, by_ref: false, binds: true },
                    init: TExpr { ty: sig.ret, span, kind: TExprKind::Call { callee: method.def, inst, args: vec![recv] } },
                    otherwise: Some(diverging(TExprKind::Break { label: None }, span)),
                };
                let mut stmts = vec![step];
                stmts.extend(block.stmts);
                TExprKind::Loop { label: None, body: TBlock { stmts, tail: block.tail, ty: Ty::Unit, diverges: false } }
            }
            Input::Source(Source::Range { start, end, inclusive, .. }) => {
                TExprKind::ForRange { label: None, var, start: Box::new(start.clone()), end: Box::new(end.clone()), inclusive: *inclusive, reversed: false, body: block }
            }
            Input::Source(Source::Windows { base, elem, size, .. }) => {
                let view_ty = Ty::Slice { elem: *elem, mutable: false, raw: false };
                let len = TExpr { ty: usize_ty(), span, kind: TExprKind::Len(Box::new(read_place(base, view_ty, span))) };
                let index = self.mint(usize_ty(), true, span);
                let at = read(index, usize_ty(), span);
                let end = add(at.clone(), size.clone(), span);
                let past_end = compare(BinOp::Gt, end.clone(), len.clone(), span);
                let stop = TStmt::Expr(TExpr { ty: Ty::Unit, span, kind: TExprKind::Break { label: None } });
                let beyond = if_stmt(past_end, TBlock { stmts: vec![stop], tail: None, ty: Ty::Unit, diverges: true }, false, span);
                let window = TExpr {
                    ty: view_ty,
                    span,
                    kind: TExprKind::SliceRange { base: base.clone(), start: Some(Box::new(at)), end: Some(Box::new(end)), inclusive: false, elem: *elem },
                };
                let bind = TStmt::Let { local: var, init: Some(window) };
                let mut stmts = vec![beyond, bind];
                stmts.extend(block.stmts);
                TExprKind::ForRange {
                    label: None,
                    var: index,
                    start: Box::new(int(0, usize_ty(), span)),
                    end: Box::new(len),
                    inclusive: false,
                    reversed: false,
                    body: TBlock { stmts, tail: block.tail, ty: Ty::Unit, diverges: block.diverges },
                }
            }
            Input::Vec { local, elem } => {
                self.locals[*local as usize].moved = true;
                TExprKind::ForVec { label: None, var, vec: Box::new(read(*local, Ty::Vec { elem: *elem }, span)), body: block }
            }
        };
        out.push(TStmt::Expr(TExpr { ty: Ty::Unit, span, kind }));
        Ok(())
    }

    /// The block `it.next()` lowers to for an iterator bound to a name: the first
    /// element taken *out* of the vector, so the next call answers with the one
    /// after it. The rest shift down, which keeps the binding in its own order for
    /// anything that reads it afterwards — that is what a name is for.
    /// `it.next()`: the first element, with every element after it moved down one
    /// place. The shift is one backend step rather than a loop of index writes,
    /// because a write releases what the slot held: for an element that owns a
    /// buffer — an `OsString`, a `String` — that would release the buffer its
    /// neighbour now owns.
    fn take_first(&mut self, it: TPlace, elem: ElemTy, span: Span) -> TBlock {
        let vec_ty = Ty::Vec { elem };
        let option = self.option_of_element(elem);
        TBlock {
            stmts: Vec::new(),
            tail: Some(Box::new(TExpr {
                ty: option,
                span,
                kind: TExprKind::VecNext(Box::new(read_place(&it, vec_ty, span))),
            })),
            ty: option,
            diverges: false,
        }
    }

    /// A vector holding `from`'s elements in the other order.
    fn reverse(&mut self, from: LocalId, elem: ElemTy, span: Span, out: &mut Vec<TStmt>) -> LocalId {
        let to = self.mint(Ty::Vec { elem }, true, span);
        out.push(TStmt::Let { local: to, init: Some(vec_new(elem, span)) });
        let i = self.mint(usize_ty(), true, span);
        out.push(TStmt::Let { local: i, init: Some(int(0, usize_ty(), span)) });
        let len = TExpr {
            ty: usize_ty(),
            span,
            kind: TExprKind::Len(Box::new(read(from, Ty::Vec { elem }, span))),
        };
        let cond = compare(BinOp::Lt, read(i, usize_ty(), span), len.clone(), span);
        let last = sub(len, int(1, usize_ty(), span), span);
        let index = sub(last, read(i, usize_ty(), span), span);
        let value = TExpr {
            ty: elem.ty(self.store),
            span,
            kind: TExprKind::Index { base: place(from), index: Box::new(index), member: None },
        };
        let push = TExpr {
            ty: Ty::Unit,
            span,
            kind: TExprKind::VecPush { base: place(to), value: Box::new(value) },
        };
        let body = TBlock {
            stmts: vec![
                TStmt::Expr(push),
                assign(i, add(read(i, usize_ty(), span), int(1, usize_ty(), span), span), span),
            ],
            tail: None,
            ty: Ty::Unit,
            diverges: false,
        };
        out.push(TStmt::Expr(TExpr { ty: Ty::Unit, span, kind: TExprKind::While { label: None, cond: Box::new(cond), body } }));
        to
    }

    /// A local of the body, unnamed so that no source name can reach it.
    pub(crate) fn mint(&mut self, ty: Ty, mutable: bool, span: Span) -> LocalId {
        let scope = *self.scopes.last().unwrap_or(&0);
        self.locals.push(LocalDecl {
            name: String::new(),
            ty,
            mutable,
            param: false,
            span,
            scope,
            moved: false,
            moved_paths: Vec::new(),
            init: true,
            assigned: true,
            untyped: false,
        });
        (self.locals.len() - 1) as LocalId
    }
}

/// `&T` for an element: the type a borrowed sequence hands for `T`, and the type a
/// written `&T` is.
///
/// One rule in one place, because two answers to "what is `&T`" is how a chain and
/// a `for` head came to disagree: a number is `Ty::PrimRef` — the pointer `*x`
/// reads — a struct is `Ty::Ref`, and everything else is named by its row in
/// `Ty::RefTo`. `&String` written in a signature is `Ty::RefTo { String }`, so a
/// chain that answered `Ty::PrimRef { String }` was a second spelling of it and
/// neither met the other.
pub(crate) fn reference_to(store: &mut Store, elem: ElemTy, mutable: bool) -> Ty {
    match elem {
        ElemTy::Adt(def) => Ty::Ref { def, mutable },
        // A scalar, and an element nothing has settled yet: a pointer to one is
        // `Ty::PrimRef`, whose pointee is the element itself, so an open integer
        // still unifies with the width a later read gives it. Naming an open
        // element from a row (`Ty::RefTo`) would freeze the variable in the table
        // and no later read could settle it.
        ElemTy::Int(_) | ElemTy::Float(_) | ElemTy::Bool | ElemTy::Char => Ty::PrimRef { elem, mutable },
        ElemTy::IntVar(_) | ElemTy::FloatVar(_) | ElemTy::GenVar(_) => Ty::PrimRef { elem, mutable },
        other => {
            let pointee = other.ty(store);
            Ty::RefTo { pointee: store.intern_pointee(pointee), mutable }
        }
    }
}

fn is_iter_name(name: &str) -> bool {
    SOURCES.contains(&name)
        || ADAPTERS.contains(&name)
        || CONSUMERS.contains(&name)
        || name == "iter_mut"
        || name == "enumerate"
}

/// The names a chain applies as a step over the sequence it is walking. `iter_mut`
/// is not one: it is a *source* (`ADAPTERS` has the rest) whose item is `&mut T`,
/// and it is answered where the sequence is read rather than here.
fn is_adapter(name: &str) -> bool {
    ADAPTERS.contains(&name)
}

fn is_consumer(name: &str) -> bool {
    CONSUMERS.contains(&name)
}

/// Whether this build can order two values of `ty`, which is what `max`/`min`
/// ask of an element. rustc's bound is `Ord`, so a float is refused there and
/// here; the rest is the set the loop's comparison is written for.
///
/// A reference is shown through to what it points at, because rustc's `Ord` for
/// `&T` is `T`'s: a chain over a `Vec<&u32>` hands `&&u32`, and refusing it
/// because the outer spelling is a pointer would refuse a program rustc runs.
fn orders(store: &Store, ty: Ty) -> bool {
    let ty = through_references(store, ty);
    matches!(ty, Ty::Int(_) | Ty::IntVar(_) | Ty::Char | Ty::Bool | Ty::String) || ty.is_text()
}

/// `ty` with every reference layer read through, which is where an ordering is
/// asked of it: `&u32` is ordered because `u32` is, and `Ty::Str` is its own
/// value rather than a pointer to one.
/// Whether rustc keeps this temporary where it was written instead of freeing it
/// with the statement: an array of plain data is rvalue-promoted into read-only
/// memory, so `[1u8, 2].iter().collect::<Vec<_>>()` builds. A vector, a `String`,
/// a call's answer and an array of anything that owns a buffer are not.
fn source_is_promotable(store: &Store, ty: Ty) -> bool {
    match ty {
        Ty::Array { elem, .. } => match elem.ty(store) {
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Unit => true,
            inner => source_is_promotable(store, inner),
        },
        _ => false,
    }
}

fn through_references(store: &Store, ty: Ty) -> Ty {
    let mut ty = ty;
    while let Some(layer) = busty_store::reference_layer(ty, &store.pointees) {
        ty = layer.ty;
    }
    ty
}

fn closure_id(ty: Ty) -> Option<u32> {
    match ty {
        Ty::Closure(id) => Some(id),
        _ => None,
    }
}

fn usize_ty() -> Ty {
    Ty::Int(IntTy::Usize)
}

fn read_place(place: &TPlace, ty: Ty, span: Span) -> TExpr {
    TExpr { ty, span, kind: TExprKind::Read { place: place.clone() } }
}
fn read(local: LocalId, ty: Ty, span: Span) -> TExpr {
    TExpr { ty, span, kind: TExprKind::Local(local) }
}

pub(crate) fn place(local: LocalId) -> TPlace {
    TPlace { local, projections: Vec::new() }
}

/// The place a checked sequence value reads, when it has one: a binding or a
/// read of a place. A value written in place (a call's answer) has none, and the
/// caller that needs one declares a local for it first.
pub(crate) fn sequence_place(value: &TExpr) -> Option<TPlace> {
    match &value.kind {
        TExprKind::Local(local) => Some(place(*local)),
        TExprKind::Read { place } => Some(place.clone()),
        _ => None,
    }
}

fn int(value: i128, ty: Ty, span: Span) -> TExpr {
    TExpr { ty, span, kind: TExprKind::Int(value) }
}

fn zero(ty: Ty, span: Span) -> TExpr {
    match ty {
        Ty::Float(_) => TExpr { ty, span, kind: TExprKind::Float(0.0) },
        _ => int(0, ty, span),
    }
}

fn some(value: TExpr, elem: ElemTy, span: Span) -> TExpr {
    TExpr { ty: Ty::Option { elem }, span, kind: TExprKind::Some(Box::new(value)) }
}

fn vec_new(elem: ElemTy, span: Span) -> TExpr {
    TExpr { ty: Ty::Vec { elem }, span, kind: TExprKind::VecNew { elem, capacity: None } }
}

fn add(left: TExpr, right: TExpr, span: Span) -> TExpr {
    let ty = left.ty;
    TExpr { ty, span, kind: TExprKind::Binary(BinOp::Add, Box::new(left), Box::new(right)) }
}

fn one(ty: Ty, span: Span) -> TExpr {
    match ty {
        Ty::Float(_) => TExpr { ty, span, kind: TExprKind::Float(1.0) },
        _ => int(1, ty, span),
    }
}

fn mul(left: TExpr, right: TExpr, span: Span) -> TExpr {
    let ty = left.ty;
    TExpr { ty, span, kind: TExprKind::Binary(BinOp::Mul, Box::new(left), Box::new(right)) }
}

fn sub(left: TExpr, right: TExpr, span: Span) -> TExpr {
    let ty = left.ty;
    TExpr { ty, span, kind: TExprKind::Binary(BinOp::Sub, Box::new(left), Box::new(right)) }
}

fn compare(op: BinOp, left: TExpr, right: TExpr, span: Span) -> TExpr {
    TExpr { ty: Ty::Bool, span, kind: TExprKind::Binary(op, Box::new(left), Box::new(right)) }
}

fn call(callee: TExpr, arg: TExpr, ret: Ty, span: Span) -> TExpr {
    TExpr { ty: ret, span, kind: TExprKind::CallValue { callee: Box::new(callee), args: vec![arg] } }
}

fn call2(callee: TExpr, first: TExpr, second: TExpr, ret: Ty, span: Span) -> TExpr {
    TExpr { ty: ret, span, kind: TExprKind::CallValue { callee: Box::new(callee), args: vec![first, second] } }
}

fn flag(value: bool, span: Span) -> TExpr {
    TExpr { ty: Ty::Bool, span, kind: TExprKind::Bool(value) }
}

/// `if cond { body }`, or `if cond { } else { body }` — the shape a `continue`
/// under a test takes without needing a negation.
fn if_stmt(cond: TExpr, body: TBlock, invert: bool, span: Span) -> TStmt {
    let empty = TBlock { stmts: Vec::new(), tail: None, ty: Ty::Unit, diverges: false };
    let (then, otherwise) = match invert {
        true => (empty, Some(Box::new(TExpr { ty: Ty::Unit, span, kind: TExprKind::Block(body) }))),
        false => (body, None),
    };
    TStmt::Expr(TExpr { ty: Ty::Unit, span, kind: TExprKind::If { cond: Box::new(cond), then, otherwise } })
}

fn assign(local: LocalId, value: TExpr, span: Span) -> TStmt {
    TStmt::Expr(TExpr {
        ty: Ty::Unit,
        span,
        kind: TExprKind::Assign { place: place(local), value: Box::new(value) },
    })
}

fn diverging(kind: TExprKind, span: Span) -> TExpr {
    TExpr { ty: Ty::Never, span, kind }
}
