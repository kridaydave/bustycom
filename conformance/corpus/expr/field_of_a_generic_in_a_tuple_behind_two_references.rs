// kind = "pass"
// stdout = "22 9\n"
// exit = 0
//
// A field of a generic struct that sits in a tuple, read through two references.
//
// The tuple's row was interned while `Pair`'s argument was an inference variable,
// so its first element was an open application, and a body's finaliser walked a
// tuple *type* (`Ty::Tuple`) while leaving a tuple *element* (`ElemTy::Tuple`)
// alone — so the row outlived the body. `(**rr).0.b` then read a field of a
// `{struct}` codegen has no layout for, a `BUSTY001` on a program rustc accepts,
// while `(**rr).1` beside it was the tuple's own second slot.
// ---
struct Pair<T> {
    a: T,
    b: T,
}

fn main() {
    let t = (Pair { a: 21i64, b: 22i64 }, 9u8);
    let r = &t;
    let rr = &r;
    println!("{} {}", (**rr).0.b, (**rr).1);
}
