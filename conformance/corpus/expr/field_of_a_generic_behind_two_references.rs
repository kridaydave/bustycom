// kind = "pass"
// stdout = "2\n4\n6\n"
// exit = 0
//
// A field read through two and three references of a *generic* struct.
//
// `let local = Pair { a: 1i64, b: 2i64 }; let r = &local; let rr = &r;` types
// `rr` as `&&Pair<i64>` while the literal's argument is still an inference
// variable, so the reference's pointee row is interned from an open application
// (`AppRef`) — and a pointee row is shared and never edited. Nothing settled it
// at the end of the body, so the open application outlived the body and codegen
// met a `&{struct}` it has no layout for: `(**rr).b` was a `BUSTY001`, an
// internal error reachable from a program rustc accepts.
//
// Three layers of borrow hold the same open application two rows down, and the
// second struct has two arguments so a clone keyed by the wrong argument list
// reads `left` for `right`.
// ---
struct Pair<T> {
    a: T,
    b: T,
}
struct Two<A, B> {
    left: A,
    right: B,
}

fn main() {
    let local = Pair { a: 1i64, b: 2i64 };
    let r = &local;
    let rr = &r;
    println!("{}", (**rr).b);

    let deeper = Pair { a: 3i64, b: 4i64 };
    let d1 = &deeper;
    let d2 = &d1;
    let d3 = &d2;
    println!("{}", (***d3).b);

    let pair = Two { left: 5i64, right: 6u64 };
    let p1 = &pair;
    let p2 = &p1;
    println!("{}", (**p2).right);
}
