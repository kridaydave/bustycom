// kind = "error"
// code = "E0599"
//
// `sort` is `[T]`'s, reached from a `Vec` through its deref. A method call takes
// that step; the fully-qualified form does not, so `Vec::sort(&mut v)` names no
// item the container declares and rustc answers E0599. The same call written
// `v.sort()` compiles on both, which is what makes this a rule about the path
// form and not about sorting.
// ---
fn main() {
    let mut v = vec![3, 1, 2];
    Vec::sort(&mut v);
    println!("{:?}", v);
}
