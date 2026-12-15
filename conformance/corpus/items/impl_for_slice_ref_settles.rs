// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// #978's own corpus program, byte for byte, and the row that used to pin it as a
// refusal. `self` in `impl<T> M for &[T]` is `&&[T]` in rustc, and the refusal was
// written because this build was thought to have no representation for one — true
// under the reading that fed the callee a *reference* to the pair, which made
// `self.len()` read the pair's address (`94425112957632`).
//
// The right answer does exist: this build spells `&[T]` as the two-word pair
// (`Ty::Slice`), so the borrow a slice impl's methods take is the pair itself —
// the rule `impl Display for str` already follows — and `busty-mir` now hands that
// pair over as it stands, beside its `Ty::Str` arm. The program is unchanged so the
// row still pins the shape that used to print the garbage.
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
