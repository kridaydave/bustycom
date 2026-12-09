# The parsed tree: three representations, and the one that was built

`--print=busty-ast-census` counts what this compiler's own tree costs, node by node,
where it is built. The rows it produced on the statements shape are the numbers every
choice below is stated against:

| row | value |
|---|---:|
| `size_of::<ExprTree>()` | 160 B |
| `size_of::<ExprKind>()` | 144 B |
| `size_of::<StmtTree>()` | 496 B |
| spans, as a share of the tree | 4% |
| bytes per node, all shapes | 210–213 B |
| tree, statements shape | **1,264 kB per 1k lines** |
| peak, statements shape | 3,696 kB per 1k lines |

Three facts follow, and they decide the design:

1. **The width is three variants', and the enum makes every variant pay for them.**
   `ExprKind` is 144 B because a tagged union is as wide as its widest member:
   `ExprKind::Macro` inlines a 32-byte `proc_macro2::TokenStream`,
   `QualifiedPath` inlines a 64-byte `TySrc`, and `For` inlines two 40-byte
   `Option<(String, Span, bool)>`. The `i128` literal is the *smallest* of those
   costs: 16-byte alignment makes a 152 B `ExprTree` round to 160, so it contributes
   8 B of padding and nothing else until it is boxed. BUST-131 measured that ladder with
   `size_of` on the real type text; its report is `reports/BUST-131.md` in the Busting
   Bro crew drive, not in this repository.
2. **A statement is three expression nodes.** `StmtForm::Let` inlines an
   `Option<ExprTree>` and an `Option<TySrc>` (`Option<TySrc>` is 64 B), so one
   statement is 496 B before its payload.
3. **A node must lose about an order of magnitude on a line.** The tree is 1,264 of a
   3,696 kB per 1k lines peak, and the target is a peak of ~670 kB per 1k lines
   (5.4x). Even with the rest of the compiler unchanged, the tree has to fall to
   ~100 kB per 1k lines — a 12.6x cut — before the peak can be under the bar. Since
   bytes per node is flat across shapes and nodes per line is 6,025 on statements,
   that is ~16 B per node, statements included.

### Where this sits on the encoding ladder, and what it is worth

BUST-131 measured the ladder by compiling the real type text with one declared
encoding changed at a time, so the rungs are `size_of` on the compiler's own types
rather than arithmetic on paper. Expression node / statement node:

| rung | change | expr | stmt |
|---|---|---:|---:|
| 0 | today | 160 | 496 |
| 1 | box the three wide payloads | 128 | 392 |
| 2 | + interned names and paths | 88 | 272 |
| 3 | + indexed children and ranges | 64 | 200 |
| 4 | a packed 16-byte node | 16 | 16 |

Two consequences that reorder the work in this document. First, **node width is a
1.25x lever on the shape we lose, not a 10x one**: the tree is 34% of the statements
peak today (1,264 of 3,696 kB per 1k lines) and would be 4% at 16 B, which moves that
shape from 0.85x to 1.25x against rustc. Second, the whole 10x budget on statements is
**52.3 B per node for everything the compiler holds**, so the tree is one of three
multipliers — the second and third being the *other trees* the compiler builds (syn's
at 176 B per expression node during the parse, ours at 160 retained until the body is
checked, then `TExpr` at a width nobody has measured; BUST-132 is measuring it) and
templates, which keep their AST for the whole compilation by design.

So the design below is built to **rung 4's end state** — a packed node at or under
16 B, with children indexed and payloads in side tables — and it is reported as the
rung it corresponds to, never as a multiplier on the peak.

### Prior art taken verbatim

None of this is a new idea, and each of the four places below arrived at the same
shape for the same reason — random access without a pointer per node:

* **Zig** (`Ast.zig`): a 16-byte node (four `u32`s) plus `extra_data: []u32`, which is
  exactly the "packed node + one side table for anything wide" split used here.
* **rowan** / **biome** / **rust-analyzer** green trees: positions are *relative*
  offsets in the token stream, never absolute ones, and the text is stored once and
  shared. Both are taken here: the span row is a signed delta from the previous node
  with a checkpoint every 64 nodes, and every name is interned once per body.
* **oxc**: an arena where `Expression<'a>` is 16 B because children are pointers into
  one allocation.
* **Cranelift** (`InstructionData`): a 16-byte fixed node with variable-length value
  lists in a separate side table — the kid-run layout below.

The originality of this unit is deliberately not the layout; it is the **invariant
analysis** in the next section and the measurement, both of which are about
`busty-syntax` specifically.

## Three candidate representations

Every candidate is stated in the *same* bytes: the node, its span, its edges, and the
side tables it needs — because a representation that saves a byte in the node and
spends two in a table has saved nothing.

### (a) An index-based arena: nodes are indices into parallel arrays

A node is a tag plus indices. Children live in a side table; nothing is boxed.

    words:  Vec<u32>   // 4-bit kind | 4-bit small field | 24-bit payload  4 B/node
    spans:  Vec<u32>   // i16 delta from the previous node + u16 width     4 B/node
    kids:   Vec<u32>   // one slot per child (and per aux payload)         4 B/edge

*Bytes per node.* `4 + 4 + 0.06` (a checkpoint every 64 nodes) `= 8.06 B` fixed, plus
4 B per child edge (0.83 edges per node on the statements shape), plus a literal
table (8 B per distinct literal on `u64`-sized values), name atoms and places.

    expr node, statements body: 8 + 2×4 (binary) ≈ 16 B
    statement node:            8 + 4 (one edge) ≈ 12 B
    whole tree, estimated:     ~100 kB per 1k lines (13x on the 1,264 kB baseline)

*Invariants it breaks.* The `ExprTree`/`ExprKind` types stop existing, so every phase
that names them compiles against a different vocabulary: a match on `&ExprKind`
becomes a match on `tree.node(id)`, and a `Box<ExprTree>` child becomes a `NodeId`
that must be passed back to the tree. A subtree cannot be owned, moved or mutated in
place — 300 `.clone()` sites in typeck, resolve and mir clone expressions or parts of
them, and each has to become either a share-by-id (legal, and *cheaper*) or an
explicit copy pass. `Debug` output needs the tree in hand. Nothing depends on node
identity today (there is no `ptr::eq`, no `HashSet<&ExprTree>`), which is what makes
the arena possible at all.

*Compiler work.* The largest of the three: an accessor layer, plus the parser, typeck,
resolve, mir and codegen walks.

### (b) A compact tagged union, wide payloads out of line

Keep `ExprKind` as a tagged union and keep every variant, but make each variant as
narrow as its widest *narrow* one: children become `ExprId(u32)`, `String`s become
interned `u32`s, `Box<i128>` replaces the inline literal.

    ExprTree  { span: Span (8), kind: ExprKind }   // align 8, no i128 left
    ExprKind  widest variant ≈ MethodCall
              { receiver: 4, name: 4, type_args: 8, args: 8, name_span: 8 }
              = 32 B of payload + 8 B tag                      ≈ 40 B
    ExprTree  ≈ 48 B                                        (3.3x smaller)
    StmtTree  Let { name: 4, span: 8, ty: Option<u32>: 8, init: 4 } ≈ 40 B  (12x)

*Bytes per node.* ~48 B, i.e. **3.3x**, and the tree lands near 340 kB per 1k lines.
Not enough on its own: at 48 B a node with 6,025 nodes per 1k lines is still 289 kB,
and the peak bar needs the tree under ~100 kB.

*Invariants it breaks.* Far fewer: the enum survives, so the 605 `ExprKind::` match
sites in typeck and the 108 in mir keep their shape; only the payload *types* change
(`Box<ExprTree>` → `ExprId`, `String` → `u32`). Widest cost is ergonomic: every
`match` arm that destructured a payload now reads the payload from a side table, so
the compiler work is a mechanical edit at ~700 sites rather than a new vocabulary.

*Compiler work.* The smallest of the three, and it does not reach the bar.

### (c) A postfix/bytecode encoding with a structural table

Expressions encoded as a prefix/postfix byte stream: an opcode byte per node, wide
payloads addressed by index into side tables, plus a structural table mapping a node
ordinal to its stream offset so a walk can be resumed.

*Bytes per node.* 1 B opcode + 4 B stream offset in the structural table + payloads
(≈4 B/node on average for literals and names) = **~9 B**, i.e. 18x. The most compact
of the three.

*Invariants it breaks.* Every random-access pattern. Typeck asks about the *same*
node twice (`is_place(expr)` then `check_result_of...`), in a different order from
evaluation; a postfix stream is linear and its nodes have no address that can be
revisited cheaply without decoding from a checkpoint. Per-node spans either vanish
(a diagnostic could no longer point at the node that is wrong) or need a parallel
table, which reintroduces 4 B of the win. Compile-time checking of the tree (a
phase that wants to *walk* twice, or in a different order than construction) becomes
a decode. MIR lowering is the one consumer this shape suits, and it is one of five.

*Compiler work.* Comparable to (a) plus a decoder, and it is the only one of the
three that could not be introduced incrementally: every read becomes a decode.

## The choice

(a) and (b) break nearly the same invariants — both replace a box with an index —
and (a) saves 3x more bytes. (c) saves more still but destroys the random-access and
per-node-span invariants that the checker depends on, and it cannot be staged.

So the prototype is **(a)**, with the two refinements that made its arithmetic close:
the small field in each node word (a literal's suffix, a path's segment count, a call's
arity) so nothing is length-prefixed, and payload slots appended to a node's kid run
so every payload is one indirection away with no second index table.

### The invariants `busty-syntax` actually depends on

A flat tree is a one-way door, so what matters more than its width is which
assumptions about the tree every phase after the parse has silently made. These are
counted from this tree, not quoted from a textbook; each row names the sites.

| # | invariant | where it is used | what a flat tree does to it |
|---|---|---|---|
| I1 | a subtree can be **owned and cloned** | `macro rules`/`derive` expansion takes and returns whole bodies (`expand_body(&BodyTree) -> Option<BodyTree>`, 2 impls); `BodyTree`, `StmtTree`, `ExprTree` all `#[derive(Clone)]`; 565 `.clone()` sites across syntax (161), typeck (163), resolve (111), mir (26), driver (103) | an id is `Copy`, so cloning a *reference* gets cheaper; but a clone that needed its own copy becomes an explicit `Tree::copy_subtree`, and expansion's "build a new body while reading the old one" doubles live nodes unless the arena is append-only |
| I2 | a node can be **revisited**, in any order | `is_place(&ExprTree)` runs, then the same node is checked; typeck asks about a node before and after its children | **preserved** — and this is precisely what rules out the postfix/bytecode design (c) |
| I3 | the tree borrows **independently of the checker's state** | `fn is_place(&self, expr: &ExprTree)`: `&self` and a reference into the tree are held at once, because the tree is owned by the caller, not by the checker | broken if the arena lives inside the checker: `self.kind(id)` and `&mut self` cannot coexist. The tree has to become a separate owner passed alongside (rustc's `&'tcx` split), which changes the signature of every recursive checker method — mechanical, wide, and the single largest cost in the conversion |
| I4 | phases implement **traits on the tree type** | `impl Names for ExprTree` (typeck), `impl Names for StmtForm` | the impls move to `(Tree, NodeId)` or to a borrowed view; a view type is the cheaper answer and is what `Tree::node` already returns |
| I5 | a body is a **self-contained value** | 39 `BodyTree` sites across syntax, typeck, driver; `ItemData::Fn(FnTree { body })` carries one | a body becomes `(arena, BodyId)`: every signature that took `&BodyTree` takes the arena too, and `FnTree` shrinks to an id (this is also what makes the arena *pay*: the body no longer travels by value) |
| I6 | **every node has a span** | 68 diagnostic sites read `expr.span` | preserved, at 4 B/node (delta + width, checkpointed, escape rows for the exceptions) — a design that dropped per-node spans for bytecode's sake would refuse to point at the node that is wrong |
| I7 | **no identity dependence** | no `ptr::eq`, no `HashSet<&ExprTree>`, no pointer-keyed map in any phase | nothing to break: this is the invariant that makes a flat tree possible at all, and it is worth stating because it is the one assumption a redesign would fail on in a compiler that had it |

Two of these are the whole argument. **I3** is why the conversion is a signature change
rather than a data-structure swap, and **I2 + I6** are why the most compact candidate
(c) is not the one chosen.

### The arithmetic, worked on the statements shape

The census gives 12,503 nodes in 2,075 lines (6,025 per 1k) and 1,263.7 kB per 1k
lines, which is 2,622 kB in the crate. The shape's generator writes 25 statements per
body (one `let` and 24 assignments) and one tail expression, so ~2,000 of those nodes
are statements and ~10,500 are expressions — and that split is checkable against the
total: `2,000 x 496 + 10,503 x 160 = 2,672 kB`, within 2% of the measured 2,622 kB.
**Statements are 16% of the nodes and 38% of the bytes**, which is why a design that
only narrows expression nodes cannot reach the bar.

The same model on the flat node (`4 + 4 + 0.06 = 8.06 B` fixed, plus 4 B per edge,
plus payload slots):

    statement node: 8.06 + 4 (one edge) + 4 (name/place slot)   ≈ 16 B
    expression node: 8.06 + 4x1.2 (edges) + payloads            ≈ 16 B
    whole tree: 2,000 x 16 + 10,503 x 16 = 200 kB, i.e. ~96 kB per 1k lines

That is **13.2x** on the boxed 1,263.7 kB per 1k lines — the target the census set — and
it is an estimate. The measurement is 18.10 B/node and 11.59x, and the 2.1 B of
difference is the part of a node the estimate had no row for: **a node carries more than
one span**. A `let`, a method, a field, a call and an assignment place each carry a
second span — the one an "unknown name" or "cannot assign" diagnostic points at — and
the first build that omitted them round-tripped into the wrong tree and was caught by
the round-trip test. With them the tree is lossless at 18.10 B per node; without them it
was 16.39 and wrong. That is the honest cost of the rung: 1.7 B per node for
diagnostics that point at the name rather than at the whole expression.

Implementation: `compiler/crates/busty-syntax/src/arena.rs`, the `BUSTY_AST_ARENA`
mode that builds a body both ways, and `scripts/ast_arena.py`.
