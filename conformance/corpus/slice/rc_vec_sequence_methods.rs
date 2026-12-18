// kind = "pass"
// stdout = "15 Some(4) Some(6) [4, 5, 6] [4, 5, 6] 3\n"
// exit = 0
//
// `[T]`'s own methods reached through a counted handle. rustc autoderefs
// `Rc<Vec<T>>` twice — to the `Vec`, then to its slice — and answers `iter`,
// `first`, `last`, `as_slice` and `to_vec` from the pair of words the vector's
// buffer names. The method walk here asks the sequence dispatch on the place
// the handle's pointer word names, so the view is read where the value lives
// rather than copied out of it: `to_vec` is the one copy, and the rest are
// borrows. `held.iter()` is the same call one `&` layer in.
// ---
use std::rc::Rc;

fn main() {
    let inner = Rc::new(vec![4u8, 5, 6]);
    let held = &inner;
    let mut total = 0u8;
    for b in held.iter() {
        total += *b;
    }
    let first = inner.first();
    let last = inner.last();
    let view = inner.as_slice();
    let copy = inner.to_vec();
    println!("{} {:?} {:?} {:?} {:?} {}", total, first, last, view, copy, inner.len());
}
