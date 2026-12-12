// kind = "error"
// code = "E0053"
//
// An operator impl's return type and the `Output` it binds have to be one type.
// Here `Output` is `i64` and the method answers `S`; accepting it would leave
// `a + b` typed `S` while `<S as Add>::Output` is `i64`, so two views of one
// impl disagree and the operator's type depends on which one a caller reads.
// ---
use core::ops::Add;

struct S(u8);

impl Add for S {
    type Output = i64;
    fn add(self, rhs: S) -> S {
        S(self.0 + rhs.0)
    }
}

fn main() {
    let a = S(1);
    let b = S(2);
    println!("{}", (a + b).0);
}
