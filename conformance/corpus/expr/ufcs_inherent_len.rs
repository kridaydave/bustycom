// kind = "pass"
// stdout = "3 false 3\n"
// exit = 0
//
// `Vec::len(&v)` and `Vec::is_empty(&v)` — the fully-qualified inherent call
// form. `Vec` is a container this build models without a def, so the path named
// nothing the resolver could walk and the call was an E0433 against the name
// itself. rustc settles the element from the receiver and calls the container's
// own method; the inherent name is the one that answers, not a trait's, which is
// what makes the second and third answers `false` and `3`.
// ---
fn main() {
    let v: Vec<i32> = vec![1, 2, 3];
    println!("{} {} {}", Vec::len(&v), Vec::is_empty(&v), Vec::len(&v));
}
