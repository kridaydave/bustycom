// kind = "error"
// code = "E0408"
// ---
//
// `Some(x) | None` binds `x` on one alternative and not the other: the body
// reads a binding the `None` path never assigned.
fn main() {
    let o = Some(1);
    match o {
        Some(x) | None => println!("{}", x),
    }
}
