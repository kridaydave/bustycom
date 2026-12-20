// kind = "error"
// code = "E0530"
// ---
//
// The refusing side of the payload position: a tuple struct's name may not be a
// binding there either, and rustc says `E0530`. Read as a binding, `Some(Q)` over
// a `Option<Q>` matched every `Some` and printed the arm for any value, where
// rustc refuses the program outright — the same class as `(Some, k)` in a tuple.
struct Q(u8);

fn main() {
    let o: Option<Q> = Some(Q(1));
    match o {
        Some(Q) => println!("one"),
        _ => println!("no"),
    }
}
