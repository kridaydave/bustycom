// kind = "error"
// code = "E0119"
//
// The other side of the blanket `impl<I: Iterator> IntoIterator for I`: a crate's own
// `impl IntoIterator for Countdown`, where `Countdown` *is* an `Iterator`, overlaps the
// blanket impl and rustc refuses it as E0119. This build answered it before the
// blanket impl existed — the two impls met in no row — so the case is what keeps the
// refusal rather than the acceptance.
//
// The neighbour that must stay admitted is `expr/for_user_into_iterator_used.rs`, whose
// `impl IntoIterator for Bag` is for a type that is not an iterator: rustc accepts that
// pair, and `coherence`'s `param_covers` asks the blanket impl's bound of the other
// impl's subject, so the two directions are one question.
// ---
struct Countdown {
    n: u32,
}

impl Iterator for Countdown {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        if self.n == 0 {
            None
        } else {
            self.n -= 1;
            Some(self.n + 1)
        }
    }
}

impl IntoIterator for Countdown {
    type Item = u32;
    type IntoIter = Countdown;
    fn into_iter(self) -> Countdown {
        self
    }
}

fn main() {
    let c = Countdown { n: 3 };
    let mut total = 0;
    for x in c {
        total += x;
    }
    println!("{}", total);
}
