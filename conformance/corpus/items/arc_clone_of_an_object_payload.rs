// kind = "pass"
// stdout = "1\n4 2\n1\n4 2\n4\n"
// exit = 0
//
// The `Arc` half of the same shape: an `Arc<dyn Speak>` block was allocated at the
// concrete payload's size, so `Arc::clone`, `Arc::strong_count`, `Arc::weak_count`
// and `Arc::downgrade` have to read the payload's width out of the table the
// handle carries. All four took a static offset and answered 0 — `strong_count`
// printed the payload's first word and `clone` wrote the increment into the
// `String`'s data pointer, then crashed on the handle it built. The counts are the
// proof: 1, then 2, and 1 again once the last original handle is dropped while a
// `Weak` and a clone are still alive.
// ---
use std::sync::Arc;

trait Speak {
    fn speak(&self) -> i64;
}

struct Echo {
    name: String,
    value: i64,
}

impl Speak for Echo {
    fn speak(&self) -> i64 {
        self.value + self.name.len() as i64
    }
}

fn main() {
    let a: Arc<dyn Speak> = Arc::new(Echo { name: String::from("xyz"), value: 1 });
    println!("{}", Arc::strong_count(&a));
    let b = Arc::clone(&a);
    println!("{} {}", b.speak(), Arc::strong_count(&a));
    let d = Arc::downgrade(&a);
    println!("{}", Arc::weak_count(&a));
    drop(a);
    match d.upgrade() {
        Some(v) => println!("{} {}", v.speak(), Arc::strong_count(&b)),
        None => println!("dead"),
    }
    println!("{}", b.speak());
}
