// kind = "pass"
// stdout = "6\n"
// exit = 0
// ---
// `self.inner.iter()` over an `Rc<Vec<u32>>`: the sequence is the value the
// handle's pointer word names, so the walk reads it where it lives — the field
// holding the address, then the read through it — instead of copying the handle's
// three words into a second owner of the buffer.
//
// proc-macro2's `RcVec::iter` returns `slice::Iter<T>` from exactly this
// receiver, and the lookup found no `iter` on `Rc` because the sequence is not
// the handle's own type. Only the calls that borrow take this door: `into_iter()`
// on an `Rc` is rustc's `E0507`, and answering it as a borrowed walk would hand
// `&T` where rustc refuses the program.
use std::rc::Rc;

struct Holder {
    inner: Rc<Vec<u32>>,
}

impl Holder {
    fn total(&self) -> u32 {
        let mut total = 0;
        for value in self.inner.iter() {
            total += value;
        }
        total
    }
}

fn main() {
    let holder = Holder { inner: Rc::new(vec![1u32, 2, 3]) };
    println!("{}", holder.total());
}
