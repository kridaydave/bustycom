// kind = "pass"
// stdout = "3 5\n"
// exit = 0
//
// A trait impl for an array whose *length* is the impl's own const parameter, with
// a concrete element and a `&self` receiver: `impl<const N: usize> Size for
// [u64; N]`. The length stands nowhere in the call, so the impl is settled from the
// receiver's own — and `N` is read as a value in the body, so a build that answered
// every array from the first instantiation it laid out prints `3` twice.
// ---
trait Size {
    fn size(&self) -> usize;
}

impl<const N: usize> Size for [u64; N] {
    fn size(&self) -> usize {
        N
    }
}

fn main() {
    let three = [1u64, 2, 3];
    let five = [4u64, 5, 6, 7, 8];
    println!("{} {}", three.size(), five.size());
}
