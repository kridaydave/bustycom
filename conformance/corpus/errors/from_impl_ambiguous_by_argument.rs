// kind = "error"
// code = "E0283"
//
// The negative of `from_impl_picked_by_argument_type.rs`: `X::from(arg)` where
// the argument's own type unifies with **two** impls. `Vec::new()` is `Vec<_>`
// with its element open, so it fits `From<Vec<u8>>` and `From<Vec<i16>>` alike
// and nothing here picks one — rustc's `E0283 type annotations needed`, which is
// a refusal and not a guess between them.
//
// This build's sentence names the call and the impls; rustc's names the vector's
// element. Both refuse at the same column.
// ---
struct S {
    n: i64,
}

impl From<Vec<u8>> for S {
    fn from(_: Vec<u8>) -> S {
        S { n: 1 }
    }
}
impl From<Vec<i16>> for S {
    fn from(_: Vec<i16>) -> S {
        S { n: 2 }
    }
}

fn main() {
    println!("{}", S::from(Vec::new()).n);
}
