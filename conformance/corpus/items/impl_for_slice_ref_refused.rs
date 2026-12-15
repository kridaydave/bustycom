// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
//
// An `impl` for a **slice reference**, refused by name rather than compiled. The
// refusal is about the receiver, not the header: `self` in `impl<T> M for &[T]`
// is `&&[T]`, a reference to a slice reference, and this build has no
// representation for one. Mapping the receiver onto the slice instead made
// `self.len()` read the pair's bytes as a length — an `impl M for &[u8]` written
// that way compiled and printed a garbage number, which is why a refusal that names
// the missing shape is what this wall gets.
//
// `impl M for &str` and `impl<T> M for Vec<T>` are ordinary headers here and are not
// refused; only the slice reference needs `&&[_]`.
// ---
trait M {
    fn m(&self) -> usize;
}

impl<'a, T> M for &'a [T] {
    fn m(&self) -> usize {
        self.len()
    }
}

fn main() {
    let v: Vec<i64> = vec![1, 2, 3];
    let s: &[i64] = &v;
    println!("{}", s.m());
}
