// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// A closure written as the argument to a method takes its own parameter types from
// the `Fn(..)` bound the method's parameter carries, the way one passed to a free
// function does. `pred(|s| s.len() ...)` is where `s` has to be the `&[u8]` the
// bound names before the body is read: without it `s` is an open variable and `len`
// is E0599 for a method rustc finds.
//
// The sibling case `generic_closure_bound_param` is the free-function spelling;
// only the callee's kind differs.
// ---
struct Buf;

impl Buf {
    fn any_of<F: Fn(&[u8]) -> bool>(&self, pred: F) -> bool {
        pred(&[1u8, 2, 3])
    }
}

fn main() {
    println!("{}", Buf.any_of(|s| s.len() == 3));
}
