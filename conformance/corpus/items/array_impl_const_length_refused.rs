// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// `impl<const N: usize, T: Show> Show for [T; N]` with a `&self` receiver: an array
// whose *element* and *length* are both the impl's parameters. The header registers
// — `impl<const N: usize> Tally for [u64; N]` answers `&self` calls, and a `self`
// receiver on `[T; N]` answers too — and the borrow this method's `self` takes is
// the two-word slice view, because this build spells `&[T; N]` as `&[T]`. The call
// builds those two words from the array's own place, and `N` is settled from the
// receiver's length before it is made.
//
// The body iterates `self` as the slice it is, which is the shape `quote`'s
// `RepAsIteratorExt for [T; N]` writes.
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
