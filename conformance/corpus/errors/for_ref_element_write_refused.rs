// kind = "error"
// code = "E0594"
//
// The item a borrowed loop binds is a reference to an element, so a write through
// it is rustc's cannot-assign-through-a-shared-reference and not a write into a copy
// the loop made. The same code both compilers give.
// ---
fn main() {
    let v = vec![1, 2, 3];
    for x in &v {
        *x = 5;
    }
    println!("{}", v[0]);
}
