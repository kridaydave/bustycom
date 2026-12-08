// kind = "error"
// code = "E0596"
//
// A `FnMut` closure is called through a mutable borrow of its binding.
// ---
fn main() {
    let mut n = 0;
    let bump = |x: i64| {
        n = n + x;
        n
    };
    println!("{}", bump(1));
}
