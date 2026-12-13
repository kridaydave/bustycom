// kind = "pass"
// stdout = "true\n1\n"
// exit = 0
//
// The tag read on a bound `Option<Rc<T>>` borrows the option: asking `is_some`
// does not move the handle out of `u`, so the end of `u`'s scope is still what
// releases it. The count after the block is rustc's 1 — a tag read that consumed
// the binding left it at 2 and leaked the block.
// ---
use std::rc::Rc;

fn main() {
    let a = Rc::new(5i64);
    let w = Rc::downgrade(&a);
    {
        let u = w.upgrade();
        println!("{}", u.is_some());
    }
    println!("{}", w.strong_count());
}
