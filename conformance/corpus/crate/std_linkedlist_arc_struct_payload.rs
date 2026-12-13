// kind = "pass"
// stdout = "20\n0\n"
// exit = 0
//
// **A known residual, pinned.** An `Arc` whose payload is a struct holding a
// `String` is admitted and still loses that `String`'s buffer: the handle arm of the
// element predicate answers "safe" because a reference count's own release runs the
// payload's destructor, and what that destructor *cannot* do is free a `String` field
// — the gap `BUST-282` owns. Measured on this head with 20 elements of a 4-byte
// payload: `80 bytes in 20 blocks definitely lost`, one block per element, and the
// same spelling with `Rc` loses the same. `Mutex<Holder{s: String}>` loses the same
// 80 bytes, so the residual is "a struct payload holding a `String`, behind any owning
// handle", not a property of `Arc`. Before the recursive predicate the whole
// payload block was also released late; the reviewer measured their two-element
// spelling at 42 bytes lost with `Arc` and 49 with `Rc`, now 10 and 9.
//
// The row is a `pass` because the program's stdout is rustc's: the leak is not a
// value. `BUST-282` closes it by giving the struct release a `String` arm, at which
// point the `Arc`/`Rc` carve-out in `layout_holds_a_string` should stop being a
// carve-out and become a recursion into the payload — and this comment should be
// replaced by the valgrind line that says zero.
// ---
use std::collections::LinkedList;
use std::sync::Arc;

struct Holder {
    s: String,
    n: i64,
}

fn main() {
    let mut list: LinkedList<Arc<Holder>> = LinkedList::new();
    for i in 0..20 {
        list.push_back(Arc::new(Holder { s: String::from("abcd"), n: i }));
    }
    let kept = list.len();
    list.clear();
    println!("{}", kept);
    println!("{}", list.len());
}
