// kind = "error"
// code = "E0592"
//
// The reference for `macros/impl_item_duplicate.rs`: two methods written by hand
// in one block. rustc's `E0592` here is about the type, not about the block, and
// the case is what "the same duplicate rule" means for a name an expansion
// writes instead.
// ---
struct S;

impl S {
    fn get(&self) -> i64 {
        1
    }
    fn get(&self) -> i64 {
        2
    }
}

fn main() {
    let s = S;
    println!("{}", s.get());
}
