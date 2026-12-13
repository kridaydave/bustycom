// kind = "pass"
// stdout = "2 1\ntrue\ntrue\nbefore\ndrop 1\nafter false\n0 0\n"
// exit = 0
//
// The value behind an `Rc` is released **once**, at the last strong handle, and a
// `Weak` outliving it does not hold the value alive — it reports `0 0` from its own
// counts after the value's `Drop` has run. The order is the point: `drop 1` prints
// at the end of the block that held the last `Rc`, and every `upgrade` after it is
// `false`.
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
    {
        let b = Rc::clone(&a);
        println!("{} {}", Rc::strong_count(&a), Rc::weak_count(&a));
        println!("{}", w.upgrade().is_some());
    }
    println!("{}", w.upgrade().is_some());
    println!("before");
    {
        let _last = a;
    }
    println!("after {}", w.upgrade().is_some());
    println!("{} {}", w.strong_count(), w.weak_count());
}
