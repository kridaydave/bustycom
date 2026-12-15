// kind = "error"
// code = "E0382"
//
// A `move` closure that captures a `String`, and a second use of the binding after
// it: the environment took the buffer, so the binding is dead — rustc's E0382.
//
// The row was accepted until `is_copy` answered for a capture's type the way it
// answers for a struct's `impl Copy`: `is_copy(Ty::String)` said true, so the
// capture was recorded as a copy and the binding stayed usable, and the two owners
// released one text. Nothing is printed before the second use, so the refusal is
// the only thing that can hide the defect.
// ---
fn main() {
    let s = String::from("owned");
    let f = move || s.len();
    println!("{}", f());
    println!("{}", s);
}
