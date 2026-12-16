// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// TLDR: a `ref mut` over a place reached through a field is a borrow of the
// field, so `*v += 2` leaves `w.p.n` at 6.
//
// This file keeps the name from the build that refused it: `BUSTY002`, "a `ref
// mut` binding of a place reached through a field or a dereference", because a
// place that was not a bare local was read into a local of its own before the
// pattern saw it and a `&mut` would have named that copy. The pattern lowering
// matches a place a pattern borrows where it is, so the refusal is gone rather
// than moved.
//
// `w.p.n` after the match is the whole point: the arm wrote the field, not a
// copy of it. The shapes over a bare local are in `pattern/ref_mut_binding.rs`.
// ---
struct Pair {
    n: i32,
}

struct W {
    p: Pair,
}

fn main() {
    let mut w = W { p: Pair { n: 4 } };
    match w.p {
        Pair { n: ref mut v } => *v += 2,
    }
    println!("{}", w.p.n);
}
