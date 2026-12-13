// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// The same call with the argument list left to inference: rustc settles `T` on `u8` from
// `&Vec<u8>`, and this row was written as a refusal when the element had no shape for
// an open argument. It does now — the element is an `ElemTy::GenVar` until the vector
// names it — so the row is the program it always described, printing `3` on both arms.
// The row keeps its path and its name: it is a case this compiler outgrew, not a new
// one, and a case that vanishes is a question the corpus stops asking.
// ---
fn first<T>(s: &[T]) -> usize {
    s.len()
}

fn main() {
    let v = vec![1u8, 2, 3];
    println!("{}", first(&v));
}
