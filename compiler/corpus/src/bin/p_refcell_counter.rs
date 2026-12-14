// `RefCell`'s borrow count, run rather than argued: two shared borrows, a mutable
// borrow refused while one is alive and taken once it ends, the write through the
// guard, `replace` and `into_inner`. This used to be four refusals — `borrow_mut`,
// `try_borrow_mut`, `replace` and `into_inner` were declared and not built, and a
// guard's `Deref` was refused too — because a `&mut` out of a shared reference is
// the one promise a source body cannot keep. The count is a `Cell<isize>` field the
// splice reads and writes, and the guard's drop gives it back, so the program runs
// and prints what rustc prints.
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(3u8);
    {
        let a = c.borrow();
        let b = c.borrow();
        println!("{} {}", *a, *b);
        match c.try_borrow_mut() {
            Ok(_) => println!("wrong"),
            Err(_) => println!("refused"),
        }
    }
    {
        let mut w = c.borrow_mut();
        *w = *w * 3;
        println!("{}", *w);
        match c.try_borrow() {
            Ok(_) => println!("wrong"),
            Err(_) => println!("exclusive"),
        }
    }
    let old = c.replace(4);
    println!("{}", old);
    match c.try_borrow_mut() {
        Ok(mut m) => {
            *m = *m + 1;
            println!("{}", *m);
        }
        Err(_) => println!("wrong"),
    }
    println!("{}", c.into_inner());
}
