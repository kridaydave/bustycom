// kind = "pass"
// stdout = "ok 1 1\n0 0 false\ndrop 1\nafter weak\n"
// exit = 0
//
// The unique arm of `Rc::try_unwrap`: `Ok` with the value moved out of the block,
// and the value read **twice** — this is the class of change that prints its first
// read correctly and corrupts the second. The block's strong count is 0 afterwards
// while the `Weak` is still alive, so that weak can no longer upgrade (rustc's
// answer), and the payload's `Drop` prints exactly once, at the `Ok` value's end of
// scope — never at the block's release, because the value moved out of it.
// ---
use std::rc::Rc;

struct Noisy(i32);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let a = Rc::new(Noisy(1));
    let w = Rc::downgrade(&a);
    match Rc::try_unwrap(a) {
        Ok(v) => {
            println!("ok {} {}", v.0, v.0);
            println!("{} {} {}", w.strong_count(), w.weak_count(), w.upgrade().is_some());
        }
        Err(_) => println!("err"),
    }
    core::mem::drop(w);
    println!("after weak");
}
