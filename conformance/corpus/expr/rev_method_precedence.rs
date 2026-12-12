// kind = "pass"
// stdout = "7\n7\n3\n2\n1\n"
// exit = 0
//
// Which `rev` a call means, three ways in one file. An inherent `rev(self)` wins over
// the trait's (`ByValue`), exactly as an inherent method wins at the same receiver
// step; an inherent `rev(&self)` on a type with no `impl DoubleEndedIterator` is the
// only candidate (`RefOnly`); and a type with only the trait's gets the `Rev` that
// walks `next_back` backwards (`TraitOnly`).
// ---
struct ByValue {
    n: u32,
}

impl ByValue {
    fn rev(self) -> u32 {
        self.n * 7
    }
}

impl Iterator for ByValue {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        self.n = self.n - 1;
        Some(self.n + 1)
    }
}

impl DoubleEndedIterator for ByValue {
    fn next_back(&mut self) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        let last = self.n;
        self.n = self.n - 1;
        Some(last)
    }
}

struct RefOnly {
    n: u32,
}

impl RefOnly {
    fn rev(&self) -> u32 {
        self.n * 7
    }
}

struct TraitOnly {
    n: u32,
}

impl Iterator for TraitOnly {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        self.n = self.n - 1;
        Some(self.n + 1)
    }
}

impl DoubleEndedIterator for TraitOnly {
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
    let by_value = ByValue { n: 1 };
    println!("{}", by_value.rev());

    let ref_only = RefOnly { n: 1 };
    println!("{}", ref_only.rev());

    let trait_only = TraitOnly { n: 3 };
    for v in trait_only.rev() {
        println!("{}", v);
    }
}
