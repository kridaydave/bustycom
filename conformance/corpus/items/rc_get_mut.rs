// kind = "pass"
// stdout = "false\n7\nfalse\ntrue\nfalse\n9\n"
// exit = 0
//
// `Rc::get_mut` and `Arc::get_mut` answer the value only while this is the only
// strong handle *and* no `Weak` besides the implicit one is alive — rustc's rule,
// because a live `Weak` could upgrade and observe the write the borrow authorizes.
// The first line is the `Weak` refusing the borrow, the third the sibling `Rc`, and
// the fourth the value after both are gone. Every line is the answer this build had
// to reach without a runtime: the block's two counts are one compare, and nothing
// moves when the test loses.
//
// Two surface pieces had to exist first and are visible here: `Option<&mut T>` with
// `T` still open (`an 'Option' of '&mut {type parameter}'' refused at resolve), and
// `Rc`'s own `Deref` — `*a` printed through the handle, which no `Rc` caller could
// write before this case.
// ---
use std::rc::Rc;
use std::sync::Arc;

fn main() {
    let mut a = Rc::new(5i64);
    let w = Rc::downgrade(&a);
    println!("{}", Rc::get_mut(&mut a).is_some());
    core::mem::drop(w);
    match Rc::get_mut(&mut a) {
        Some(v) => {
            *v = 7;
        }
        None => {}
    }
    println!("{}", *a);
    let b = Rc::clone(&a);
    println!("{}", Rc::get_mut(&mut a).is_some());
    core::mem::drop(b);
    println!("{}", Rc::get_mut(&mut a).is_some());

    let mut c = Arc::new(2i64);
    let aw = Arc::downgrade(&c);
    println!("{}", Arc::get_mut(&mut c).is_some());
    core::mem::drop(aw);
    match Arc::get_mut(&mut c) {
        Some(v) => {
            *v = 9;
        }
        None => {}
    }
    println!("{}", *c);
}
