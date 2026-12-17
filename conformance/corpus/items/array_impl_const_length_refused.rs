// kind = "refuse"
// code = "BUSTY002"
// stdout = "6\n"
// exit = 0
//
// `impl<const N: usize, T: Show> Show for [T; N]` with a `&self` receiver: an array
// whose *element* and *length* are both the impl's parameters. The header registers
// — `impl<const N: usize> Tally for [u64; N]` answers `&self` calls, and a `self`
// receiver on `[T; N]` answers too — but this build reads a `&array` as the slice
// view (`&[T]`), which carries no length, so a `[T; N]` method that borrows `self`
// is reached by a receiver `N` can never be settled from. Refused at the method by
// name rather than carried into codegen as an internal error.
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
