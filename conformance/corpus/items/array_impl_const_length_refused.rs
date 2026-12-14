// kind = "refuse"
// code = "BUSTY002"
// stdout = "6\n"
// exit = 0
//
// The length that is still a parameter: `impl<const N: usize, T: Show> Show for
// [T; N]`. An array whose element is the impl's parameter is a template this
// build keys a call on, but its length is part of the key — `[T; 3]`'s impl
// answers threes and nothing else — and one impl written once for every length
// has no key at all. Refused at the header, naming both open positions, rather
// than registered under a shape no call settles.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Val(i64);

impl Show for Val {
    fn show(&self) -> i64 {
        self.0
    }
}

impl<const N: usize, T: Show> Show for [T; N] {
    fn show(&self) -> i64 {
        let mut total = 0;
        for e in self {
            total += e.show();
        }
        total
    }
}

fn main() {
    println!("{}", [Val(1), Val(2), Val(3)].show());
}
