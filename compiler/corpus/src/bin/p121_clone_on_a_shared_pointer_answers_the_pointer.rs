//! `clone` on a shared pointer answers the *pointer*, not the value it shares.
//! `Rc<String>` and `Arc<String>` implement `Clone` themselves, and that impl is
//! rustc's first candidate for `r.clone()`; this build carried no `Clone` row for
//! either, so the deref walk answered `String` — the same text, one strong count
//! instead of two, and no error anywhere.
//!
//! Every line prints the strong count beside the size, so a clone of the value
//! cannot print what a clone of the handle prints: an `Rc` is 8 bytes and a
//! `String` is 24, and the count is what tells two handles from one.
//!
//! The last block is the guard the other way round: `Cow<str>` carried a `Clone`
//! row already, and it must keep answering the `Cow` and not the text it borrows.

use std::borrow::Cow;
use std::mem::size_of_val;
use std::rc::Rc;
use std::sync::Arc;

fn main() {
    // A method call on a *reference* to the handle.
    let rc: Rc<String> = Rc::new(String::from("abcd"));
    let borrow: &Rc<String> = &rc;
    let cloned = borrow.clone();
    println!("rc-ref {} {}", Rc::strong_count(&rc), size_of_val(&cloned));

    // And on the handle itself.
    let cloned = rc.clone();
    println!("rc-own {} {}", Rc::strong_count(&rc), size_of_val(&cloned));
    let _ = cloned;

    let arc: Arc<String> = Arc::new(String::from("abcd"));
    let cloned = arc.clone();
    println!("arc {} {}", Arc::strong_count(&arc), size_of_val(&cloned));
    let _ = cloned;

    let cow: Cow<str> = Cow::Borrowed("abcd");
    let cloned = cow.clone();
    match cloned {
        Cow::Borrowed(text) => println!("cow borrowed {}", text),
        Cow::Owned(text) => println!("cow owned {}", text),
    }
}
