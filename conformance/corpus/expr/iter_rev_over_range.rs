// kind = "pass"
// stdout = "2\n1\n0\n"
// exit = 0
//
// `core::iter::Rev` names what a reversed walk is: the import resolves from the
// shipped `core::iter`, and `(0..3).rev()` walks the range backwards. (rustc warns
// that the import is unused — nothing here can construct a `Rev`, so naming it is
// the whole of the case.)
// ---
use core::iter::Rev;

struct Countdown {
    n: u32,
}

impl Iterator for Countdown {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        self.n = self.n - 1;
        Some(self.n + 1)
    }
}

fn main() {
    for v in (0..3).rev() {
        println!("{}", v);
    }
}
