// kind = "refuse"
// code = "BUSTY002"
// stdout = "1 1\n"
// exit = 0
//
// The seven-line repro: a mutable borrow written inline, incremented through, then
// two shared borrows printed. rustc prints `1 1`. This build refuses it before any of
// the borrow machinery runs: the increment through the temporary is a compound
// assignment to a place whose evaluation has a side effect, and the lowering refuses
// that by name rather than evaluating the call twice.
// ---
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(0i32);
    *c.borrow_mut() += 1;
    println!("{} {}", c.borrow(), c.borrow());
}
