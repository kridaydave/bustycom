// kind = "pass"
// stdout = "1 true\n"
// exit = 0
//
// `c.borrow_mut().take()` goes through `DerefMut` and hands `Option::take` a
// reference returned by a call. That is the shape `procmacro2`'s `RefCell`
// wrappers and syn's error context write, and it is the one whose `take`
// returned a `Vec` whose length was the stack pointer before the fix.
// ---
use std::cell::RefCell;

fn main() {
    let c: RefCell<Option<Vec<String>>> = RefCell::new(Some(vec!["a".to_string()]));
    let v = c.borrow_mut().take().unwrap();
    println!("{} {}", v.len(), c.borrow().is_none());
}
