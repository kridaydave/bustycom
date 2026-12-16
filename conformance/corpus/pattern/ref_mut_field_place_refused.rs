// kind = "refuse"
// code = "BUSTY002"
// phrase = "a `ref mut` binding of a place reached through a field or a dereference"
// stdout = "6\n"
// exit = 0
// ---
// A `ref mut` over a place reached through a field: `w.p` is a `Pair` inside a
// struct, and the binding is a `&mut` to its `n`. rustc matches the place where it
// is, so `*v += 2` leaves 6.
//
// This build reads a place that is not a bare local into a local of its own before
// the pattern sees it, so a `&mut` into it would name that copy: the arm would
// write the copy and `w.p.n` would still read 4. Refusing by name is what keeps a
// copy's answer from being printed as the place's; matching such a place in place
// is a change to the pattern lowering that this unit does not carry.
//
// The three shapes it does carry are in `pattern/ref_mut_binding.rs`, and they are
// all over a bare local: `let S { a: ref mut x, .. } = s;` over a `mut` binding,
// a match arm over one, and `Some(ref mut v)` over an option the scrutinee owns.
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
