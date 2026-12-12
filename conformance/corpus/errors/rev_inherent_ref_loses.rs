// kind = "error"
// code = "E0277"
//
// The other half of the precedence: an inherent `rev(&self)` does not win over
// `DoubleEndedIterator::rev(self)` — rustc's probe takes the by-value receiver first,
// so `holder.rev()` is a `Rev<Holder>` and `{}` on one is the missing `Display`.
// ---
struct Holder {
    n: u32,
}

impl Holder {
    fn rev(&self) -> u32 {
        self.n * 7
    }
}

impl Iterator for Holder {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        self.n = self.n - 1;
        Some(self.n + 1)
    }
}

impl DoubleEndedIterator for Holder {
    fn next_back(&mut self) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        let last = self.n;
        self.n = self.n - 1;
        Some(last)
    }
}

fn main() {
    let h = Holder { n: 1 };
    println!("{}", h.rev());
}
