// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// A closure written as the argument to an associated function — no receiver, so the
// written argument list is the whole signature — takes its parameter types from the
// parameter's `Fn(..)` bound exactly as it does at a method or a free function.
// `B::any_of(|s| s.len() ...)` is the shape: `s` is the `&[u8]` the bound names.
// ---
struct B;

impl B {
    fn any_of<F: Fn(&[u8]) -> bool>(pred: F) -> bool {
        pred(&[1u8, 2, 3])
    }
}

fn main() {
    println!("{}", B::any_of(|s| s.len() == 3));
}
