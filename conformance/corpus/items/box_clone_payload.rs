// kind = "pass"
// stdout = "orig orig 1 9\nheap heap\n5 5\n"
// exit = 0
//
// `Box<T>`'s own `Clone`: rustc clones the pointee into a **fresh** allocation, so
// the clone is a block of its own and the original keeps its. The first line is
// what tells a real clone from an alias: the clone's `n` is written to 9 and the
// original still reads 1. A build that aliased the two would print 9 twice.
//
// The payload owns a `String`, so the two blocks hold two buffers: a copy that
// shared one header would free it twice, and the case would abort rather than print.
//
// The second line clones a `Box<String>` (the buffer, not the header, is what is
// copied), and the third a `Box<i64>`, whose pointee is `Copy`.
// ---
#[derive(Clone)]
struct Payload {
    text: String,
    n: i64,
}

fn main() {
    let a = Box::new(Payload { text: String::from("orig"), n: 1 });
    let mut b = a.clone();
    b.n = 9;
    println!("{} {} {} {}", a.text, b.text, a.n, b.n);
    let s = Box::new(String::from("heap"));
    let t = s.clone();
    println!("{} {}", &*s, &*t);
    let x = Box::new(5_i64);
    let y = x.clone();
    println!("{} {}", *x, *y);
}
