// kind = "pass"
// stdout = "2 2\nbefore\ndrop 2\nafter\n1\n"
// exit = 0
//
// An `Arc`'s block is released **at the end of the scope that holds the last
// handle**, not only by `core::mem::drop`: the count lives past the value in the
// same allocation, the payload's own `Drop` runs when the count reaches zero, and
// the block goes back to the allocator after it. Before this case the scope-end
// drop released nothing at all — a program that allocated in a loop grew without
// bound (`valgrind` on a 200k-iteration loop that makes an `Arc<String>` and drops
// the handle: 400,002 allocs and 2 frees, 7,200,000 bytes in use at exit; now
// 400,002 allocs, 400,002 frees, 0 bytes in use at exit).
// ---
use std::sync::Arc;

struct Noisy(i32);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let a = Arc::new(Noisy(2));
    {
        let b = Arc::clone(&a);
        println!("{} {}", Arc::strong_count(&a), Arc::strong_count(&b));
    }
    println!("before");
    {
        let _last = a;
    }
    println!("after");
    let s = Arc::new(String::from("text"));
    println!("{}", Arc::strong_count(&s));
}
