// kind = "pass"
// stdout = "1 0\n2 0\n2 1\ntrue true\ntrue 3\n2 1\n1\n"
// exit = 0
//
// `Rc` is one allocation with a strong count, a weak count and the value, and the
// counts this prints are rustc's: `weak_count` is the weak handles *besides* the
// implicit one every strong handle owns (so 0 after the first clone, 1 after a
// `downgrade`), and a `Weak` that is still alive answers `None` from `upgrade` only
// once the last strong handle is gone. The payload is a `Vec<u8>` here on purpose:
// the last strong handle frees the buffer, which is glue no `Drop` impl in this
// build writes.
// ---
use std::rc::Rc;

fn main() {
    let a = Rc::new(7i32);
    println!("{} {}", Rc::strong_count(&a), Rc::weak_count(&a));
    let b = Rc::clone(&a);
    println!("{} {}", Rc::strong_count(&a), Rc::weak_count(&a));
    let w = Rc::downgrade(&a);
    println!("{} {}", Rc::strong_count(&a), Rc::weak_count(&a));
    println!("{} {}", Rc::ptr_eq(&a, &b), Rc::ptr_eq(&a, &a));
    {
        let up = w.upgrade();
        println!("{} {}", up.is_some(), w.strong_count());
    }
    println!("{} {}", Rc::strong_count(&a), Rc::weak_count(&a));
    let named: Rc<Vec<u8>> = Rc::new(vec![1u8, 2, 3]);
    println!("{}", Rc::strong_count(&named));
}
