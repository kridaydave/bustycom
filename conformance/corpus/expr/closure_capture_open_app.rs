// kind = "pass"
// stdout = "1\n1\n1\n2\n5\n1\n"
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
}
