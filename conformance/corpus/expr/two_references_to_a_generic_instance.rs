// kind = "pass"
// stdout = "20 10\n11 21\n"
// exit = 0
// ---
// `&&Pair<i64>` — a reference to a reference to a generic instantiation.
//
// One surface type had two spellings and nothing that unifies them: a written
// `&&Pair<i64>` is `RefTo` over the `Ty::Ref` row, while `&(&value)` — where the
// value's own type has settled to a generic application — answers `PrimRef` over an
// `ElemTy::RefTo` row. The call then refused a program rustc runs,
// `E0308 expected &&Pair, found &{ref}`, and the element table's `{ref}` placeholder
// for a reference row was the tell.
//
// Both spellings name one word over the value, so the pair now unifies: the pointees
// meet under the checker's existing `Ref`/`AppRef` rule and the answer is the
// written `RefTo` form, which is the one the encoder reads. The reads below are the
// parameter's field (twice, so a fix that only made the call type is not enough) and
// two fields behind a second reference to a generic instantiated at a struct.
//
// Deliberately not here: `(**local)` on a `&&Pair<i64>` binding, which is an internal
// error of its own (`BUSTY001`, `a dereference of a &{struct}`) on master for a reason
// upstream of this rule — the binding's `PrimRef` over an `ElemTy::RefTo` row reaches
// the encoder with the application still inside the pointee table. That shape is its
// own unit; folding it in here would hide a build failure behind this one.
struct Pair<T> {
    first: T,
    second: T,
}

struct Inner {
    x: u64,
}

fn second(p: &&Pair<i64>) -> i64 {
    (**p).second
}

fn first_field(p: &&Pair<i64>) -> i64 {
    (**p).first
}

fn first_of_inner(p: &&Pair<Inner>) -> u64 {
    (**p).first.x
}

fn second_of_inner(p: &&Pair<Inner>) -> u64 {
    (**p).second.x
}

fn main() {
    let g = Pair { first: 10i64, second: 20i64 };
    let r = &g;
    let rr = &r;
    println!("{} {}", second(rr), first_field(rr));

    let h = Pair { first: Inner { x: 11 }, second: Inner { x: 21 } };
    let hr = &h;
    let hrr = &hr;
    println!("{} {}", first_of_inner(hrr), second_of_inner(hrr));
}
