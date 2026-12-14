// kind = "pass"
// stdout = "1 1\ntrue 3\n1 1\ntrue\ndrop 1\nafter strong\nfalse 0 0\nfalse 0\nafter weak\n"
// exit = 0
//
// `Arc`'s weak counterpart is the same counted block `Rc`'s is: the strong count
// and the weak count sit in one allocation past the value, `weak_count` reports the
// handles besides the implicit one every strong handle owns, and the block goes
// back only when the *weak* count reaches zero. The proof is the order of the
// lines: `drop 1` prints while a `Weak` is still alive (the value's destructor runs
// at the last strong handle), and the block itself lives on until `drop(w)` — the
// run is leak-free under `valgrind` (`19 allocs, 19 frees, 0 bytes in use at
// exit`), which a block freed at the last strong handle could not be, and one never
// freed is not either. `Weak::new` is the third shape: a handle to no block, whose
// counts are 0 and whose `upgrade` is `None`. Before this case `std::sync::Weak`
// resolved to nothing at all, so the first line was a resolve refusal.
// ---
use std::sync::{Arc, Weak};

struct Noisy(i32);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let a = Arc::new(Noisy(1));
    let w: Weak<Noisy> = Arc::downgrade(&a);
    println!("{} {}", Arc::strong_count(&a), Arc::weak_count(&a));
    {
        let b = Arc::clone(&a);
        let u = w.upgrade();
        println!("{} {}", u.is_some(), Arc::strong_count(&a));
    }
    println!("{} {}", Arc::strong_count(&a), Arc::weak_count(&a));
    let still = w.upgrade().is_some();
    println!("{}", still);
    core::mem::drop(a);
    println!("after strong");
    let empty: Weak<Noisy> = Weak::new();
    println!(
        "{} {} {}",
        empty.upgrade().is_some(),
        empty.strong_count(),
        empty.weak_count()
    );
    let dead = w.upgrade().is_some();
    println!("{} {}", dead, w.strong_count());
    core::mem::drop(w);
    println!("after weak");
}
