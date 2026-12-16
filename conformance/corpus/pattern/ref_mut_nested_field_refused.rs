// kind = "refuse"
// code = "BUSTY002"
// phrase = "a `ref mut` binding inside a field's own pattern"
// stdout = "12\n"
// exit = 0
// ---
// A `ref mut` inside a field's own pattern: `W { p: Pair { n: ref mut v } }` matches
// the inner pattern against the field `p`, and this build reads such a field out
// of the scrutinee into a local of its own before matching it. The local is a
// copy, so a `&mut` into it would name the copy: `*v *= 3` would leave `w.p.n`
// at 4 and rustc prints 12.
//
// Refusing it by name is what keeps the difference between a program that changes
// the field and one that changes a copy from being an answer this build prints.
// Holding the field by reference for the inner pattern — `W { p: ref mut f }` on
// its own is the same field, one level up — is the widening this arm does not
// carry.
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
