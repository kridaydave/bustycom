// kind = "pass"
// stdout = "12\n"
// exit = 0
//
// TLDR: a `ref mut` inside a field's own pattern writes the field: `W { p: Pair
// { n: ref mut v } }` borrows `w.p.n`, so `*v *= 3` leaves 12.
//
// This file keeps the name from the build that refused it: `BUSTY002`, "a `ref
// mut` binding inside a field's own pattern", because a field with structure
// inside it was read out of the scrutinee into a local and the `&mut` would have
// pointed at that copy. A nested field whose own pattern borrows is now matched
// where the field is, so the refusal has nothing left to refuse.
//
// The read after the match is what separates the two answers: the field prints
// 12, and a build matching through a copy prints 4.
// ---
struct Pair {
    n: i32,
}

struct W {
    p: Pair,
}

fn main() {
    let mut w = W { p: Pair { n: 4 } };
    match w {
        W { p: Pair { n: ref mut v } } => *v *= 3,
    }
    println!("{}", w.p.n);
}
