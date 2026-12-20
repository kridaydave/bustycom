// `X::from(arg)` where the argument's type is open and fits two impls: `Vec::new()`
// is `Vec<_>`, so `From<Vec<u8>>` and `From<Vec<i16>>` both apply and nothing here
// picks one. rustc's E0283, not a guess between them — the negative of the
// argument-typed selection `p102_from_impl_by_argument` pins.
struct S { n: i64 }
impl From<Vec<u8>> for S { fn from(_: Vec<u8>) -> S { S { n: 1 } } }
impl From<Vec<i16>> for S { fn from(_: Vec<i16>) -> S { S { n: 2 } } }
fn main() { println!("{}", S::from(Vec::new()).n); }
