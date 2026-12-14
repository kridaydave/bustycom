// kind = "pass"
// stdout = "6 3 30 2\n"
// exit = 0
//
// The two consuming halves of the iterator protocol: `Extend` takes a walk and
// absorbs it in place, `FromIterator` builds a value from one. Both are generic
// over the source iterator — `fn extend<I: IntoIterator<Item u8>>(&mut self, it: I)`
// in rustc's spelling, whose bound names the trait's own item parameter `A` from
// inside the method's list — and that is the shape `proc-macro2` writes six times
// on `TokenStream`. Before `core::iter` declared either trait this program was
// `E0405 cannot find trait Extend in this scope`; the totals below are what rustc
// prints.
// ---
struct Bag {
    total: u32,
    seen: usize,
}

impl Extend<u8> for Bag {
    fn extend<I: IntoIterator<Item = u8>>(&mut self, it: I) {
        let mut walk = it.into_iter();
        loop {
            match walk.next() {
                Some(v) => {
                    self.total += v as u32;
                    self.seen += 1;
                }
                None => break,
            }
        }
    }
}

impl FromIterator<u8> for Bag {
    fn from_iter<I: IntoIterator<Item = u8>>(it: I) -> Bag {
        let mut bag = Bag { total: 0, seen: 0 };
        bag.extend(it);
        bag
    }
}

fn main() {
    let mut b = Bag { total: 0, seen: 0 };
    b.extend(vec![1u8, 2, 3]);
    let c = Bag::from_iter(vec![10u8, 20]);
    println!("{} {} {} {}", b.total, b.seen, c.total, c.seen);
}
