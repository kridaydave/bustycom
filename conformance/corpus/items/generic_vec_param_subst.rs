// kind = "pass"
// stdout = "2 3\n"
// exit = 0
//
// A parameter whose declared type is `Vec<T>`: the element is the only thing the
// instantiation can settle, and it is an `ElemTy`, so both substitutions — the one
// that builds the call's shape and the one that builds the callee's declared type —
// have to walk it. Neither did, and the argument met the callee's own `T`:
// `expected {type parameter}, found i64` for a program rustc accepts.
// ---
fn vec_len<T>(xs: Vec<T>) -> usize {
    xs.len()
}

fn main() {
    let v = vec![1i64, 2];
    println!("{} {}", vec_len(v), vec_len(vec![1i64, 2, 3]));
}
