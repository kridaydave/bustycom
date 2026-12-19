// kind = "refuse"
// stdout = "1\n"
// exit = 0
// code = "BUSTY002"
//
// A lookahead the crate writes for itself: the item it has already pulled is held
// in `Option<I::Item>` and `peek` hands out a borrow *of that cache*, so its return
// type is `Option<&I::Item>`. rustc builds and runs this; this build has no
// representation for a reference to an associated type inside an `Option` payload,
// which is the sentence below. It is *not* the reason `core::iter::Peekable` is
// missing any more: that name is spliced as the sequence the walk already is, so
// `csv`'s `deserializer.rs:151` resolves and its `peek` is the sequence's `first`
// (`conformance/corpus/expr/iter_peekable_over_a_crate_iterator.rs`). What remains
// here is a *user-written* cache over a projection, and a type this build lays out
// cannot hold one.
// ---
struct Lookahead<I: Iterator> {
    iter: I,
    peeked: Option<I::Item>,
}

impl<I: Iterator> Lookahead<I> {
    fn peek(&mut self) -> Option<&I::Item> {
        if self.peeked.is_none() {
            self.peeked = self.iter.next();
        }
        match &self.peeked {
            Some(item) => Some(item),
            None => None,
        }
    }
}

fn main() {
    let mut walk = Lookahead { iter: [1u8, 2].into_iter(), peeked: None };
    let first = match walk.peek() {
        Some(item) => *item,
        None => 0,
    };
    println!("{}", first);
}
