// `impl Trait` in return position: the hidden type is the tail's concrete
// type, settled when the declaring body is checked — here a closure
// answering an `impl FnOnce` bound, called by its caller.
fn make() -> impl FnOnce() -> i64 {
    || 5
}

fn main() {
    let f = make();
    println!("{}", f());
}
