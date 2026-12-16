// kind = "error"
// code = "E0599"
//
// The other side of `x[i]`: a *written* `x.index(i)` needs `Index` in scope, and
// rustc's `E0599` says which trait would provide it. The index expression does not
// — that lowering is the operator's, not a name the program wrote — so the same
// impl answers `x[0]` here and not `x.index(0)`, which is the rule this case pins
// against `items/index_impl_user_type` (where `Index` is imported).
// ---
struct S(Vec<i64>);

impl core::ops::Index<usize> for S {
    type Output = i64;

    fn index(&self, at: usize) -> &Self::Output {
        &self.0[at]
    }
}

fn main() {
    let s = S(vec![5]);
    println!("{}", *s.index(0));
}
