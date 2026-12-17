// kind = "refuse"
// code = "BUSTY002"
// stdout = "11\n"
// exit = 0
//
// `&make()[0]`: the base owns its buffer, so the reference the `index` call hands
// back would point into a temporary that this build drops at the end of the
// statement. rustc extends that temporary's life to the end of the enclosing
// block; the rule is part of the borrow checker this build does not have, and
// reading through the extension is an address of freed words rather than a wrong
// answer that looks right.
//
// A base that is *itself* a reference is the shape that works, because what the
// index borrows is the referent and not the temporary —
// `&cmd.get_keymap()[&key]` in `items/index_impl_user_type`. The value read
// `make()[0]` is fine too: it copies the output before the temporary goes away.
// ---
use std::ops::Index;

struct M {
    v: Vec<i64>,
}

impl Index<usize> for M {
    type Output = i64;

    fn index(&self, at: usize) -> &Self::Output {
        &self.v[at]
    }
}

fn make() -> M {
    M { v: vec![11, 22] }
}

fn main() {
    let t = &make()[0];
    println!("{}", *t);
}
