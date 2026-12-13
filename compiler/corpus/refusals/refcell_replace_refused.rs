// `replace` writes through a shared reference and reads the old value back, which is
// the same store `borrow_mut` promises. It is declared so the name resolves and
// refused at the call by name.
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(7i32);
    let v = c.replace(9i32);
    println!("{}", v);
}
