// kind = "refuse"
// stdout = "1\n"
// exit = 0
// code = "BUSTY002"
//
// The shape `core::iter::Peekable` needs, reduced to ten lines: a lookahead holds
// the item it has already pulled in `Option<I::Item>` and `peek` hands out a
// borrow *of that cache*, so its return type is `Option<&I::Item>`. rustc builds
// and runs this; this build has no representation for an `Option` payload that is
// a reference to an associated type, which is why `Peekable` is refused by name
// in `resolve` (`csv`'s `deserializer.rs:151`) rather than spliced — a splice of
// rustc's own `Peekable` reaches exactly this sentence from `<core>`.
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
