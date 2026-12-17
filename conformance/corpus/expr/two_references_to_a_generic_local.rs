// kind = "pass"
// stdout = "10 20\n11 21\n2 3\n"
// exit = 0
// ---
// A `&&Pair<i64>` **binding** read through both dereferences.
//
// The parameter form of this shape (`expr/two_references_to_a_generic_instance.rs`)
// was a refusal the checker answered; the local form was worse — an internal error.
// A local `&&T` is spelled `PrimRef` over an `ElemTy::RefTo` row, and when `T` was a
// generic instantiation that row still held the *application* when the module was
// built, so the encoder met a dereference it had no type for and said so:
//
//     error[BUSTY001]: code generation for def N is not possible in this build
//                      (backend: native): a dereference of a `&{struct}`
//
// on a program rustc runs. A `BUSTY001` is the build saying it broke, not that the
// program is beyond it, so it is the class no lane may ship. The instantiation now
// settles through the reference-of-a-reference row, and this case pins the value on
// both backends: a `&&Pair<Inner>` local and a `&&Pair<Pair<i64>>` local are read
// here too, because a settle that took only the scalar instantiation would leave the
// other two answering an address.
struct Pair<T> {
    first: T,
    second: T,
}

struct Inner {
    x: u64,
}

fn main() {
    let g = Pair { first: 10i64, second: 20i64 };
    let r = &g;
    let rr = &r;
    println!("{} {}", (**rr).first, (**rr).second);

    let h = Pair { first: Inner { x: 11 }, second: Inner { x: 21 } };
    let hr = &h;
    let hrr = &hr;
    println!("{} {}", (**hrr).first.x, (**hrr).second.x);

    let n = Pair { first: Pair { first: 1i64, second: 2i64 }, second: Pair { first: 3i64, second: 4i64 } };
    let nr = &n;
    let nrr = &nr;
    println!("{} {}", (**nrr).first.second, (**nrr).second.first);
}
