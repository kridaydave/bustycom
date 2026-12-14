// kind = "pass"
// stdout = "1\n1\n1\n2\n5\n1\n3\n4\n3\n"
// exit = 0
//
// A capture whose type was still an open application when the closure was built
// is laid out at the instantiation the creating body settled it to: `Rc::new(5)`
// is `Rc<?0>` while the closure value is built, and the environment's field type
// is rewritten with the argument's settling rather than left naming the
// application row. A field left at the row is a body codegen refuses; one
// rewritten to a narrower argument would print a wrong count, so the fourth line
// is the load-bearing one — a second `Rc` to the same allocation is held alive
// across the call, and only an environment holding the real pointer reads `2`.
//
// The last three lines ask a method of the *pointee* of a captured smart pointer,
// which reads the pointer's address word out of the environment. The frame slot
// the checker names a capture by is never filled, so addressing that slot instead
// of the environment field printed a length no vector had — `0` under one
// backend and a pointer-shaped number under the other. Finally, an annotated
// `Rc<Vec<usize>>` reaches the same read with no open application anywhere, which
// is why the case would have caught the slot even without the settling above.
// ---
use std::rc::Rc;

fn take<F: Fn() -> usize>(f: F) -> usize {
    f()
}

struct Wrap<T> {
    it: T,
}

fn main() {
    let r = Rc::new(5);
    println!("{}", take(move || Rc::strong_count(&r)));
    let s = Rc::new(String::from("hi"));
    println!("{}", take(move || Rc::strong_count(&s)));
    let v = Rc::new(vec![1usize, 2, 3]);
    println!("{}", take(move || Rc::strong_count(&v)));
    let shared = Rc::new(7);
    let _second = Rc::clone(&shared);
    println!("{}", take(move || Rc::strong_count(&shared)));
    let w = Wrap { it: vec![1usize, 2, 3, 4, 5] };
    println!("{}", take(move || w.it.len()));
    let t = (Rc::new(5), 7usize);
    println!("{}", take(move || Rc::strong_count(&t.0)));
    let inner = Rc::new(vec![9usize, 8, 7]);
    println!("{}", take(move || inner.len()));
    let text = Rc::new(String::from("abcd"));
    println!("{}", take(move || text.len()));
    let fixed: Rc<Vec<usize>> = Rc::new(vec![6usize, 5, 4]);
    println!("{}", take(move || fixed.len()));
}
