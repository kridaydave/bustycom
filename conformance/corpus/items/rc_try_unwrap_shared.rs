// kind = "pass"
// stdout = "err 2 2\nstill 2 1\ndrop 2\n"
// exit = 0
//
// The shared arm of `Rc::try_unwrap`: `Err` with the handle handed back
// **unchanged** — the strong count is still 2 and the value still reads 2 — and the
// block drops cleanly when the last handle goes. A release taken while building the
// `Err` would print the payload's `Drop` here at 2 with a live sibling, and the
// second read would be a use-after-free.
// ---
use std::rc::Rc;

struct Noisy(i32);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let b = Rc::new(Noisy(2));
    let c = Rc::clone(&b);
    match Rc::try_unwrap(b) {
        Ok(_) => println!("ok"),
        Err(r) => {
            let inner: &Noisy = &*r;
            println!("err {} {}", inner.0, Rc::strong_count(&r));
        }
    }
    let shared: &Noisy = &*c;
    println!("still {} {}", shared.0, Rc::strong_count(&c));
}
