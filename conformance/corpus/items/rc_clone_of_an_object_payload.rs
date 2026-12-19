// kind = "pass"
// stdout = "1\n10 2\n1\n10 3\n10\n"
// exit = 0
//
// `Rc<dyn Speak>` is a handle over an *object*: the block was written at `Echo`'s
// size, and no type the handle names has that size any more — the payload's width
// is in the table the handle's second word points at, and nowhere else. Every
// reference count on such a handle has to read that table: `Rc::clone` used a
// statically zero offset, so it incremented the payload's own first word (the
// `String`'s data pointer) and then handed back a handle whose table word fix-up
// pointed nowhere — a SIGSEGV from one `Rc::clone`, which is ordinary code, and a
// `strong_count` that read the payload instead of the count. The counts here are
// the proof: they are 1, then 2, then 3 while the upgraded handle is alive, and
// `weak_count` reports the one `downgrade` made. The payload carries a `String` on
// purpose — under the old offset the increment wrote into the string's data word,
// so a heap corruption and a crash are both what a regression looks like here.
// ---
use std::rc::Rc;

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
    let a: Rc<dyn Speak> = Rc::new(Echo { name: String::from("abc"), value: 7 });
    println!("{}", Rc::strong_count(&a));
    let b = Rc::clone(&a);
    println!("{} {}", b.speak(), Rc::strong_count(&a));
    let w = Rc::downgrade(&a);
    println!("{}", Rc::weak_count(&a));
    match w.upgrade() {
        Some(v) => println!("{} {}", v.speak(), Rc::strong_count(&a)),
        None => println!("dead"),
    }
    drop(a);
    println!("{}", b.speak());
}
