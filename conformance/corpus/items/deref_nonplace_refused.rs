// kind = "refuse"
// code = "BUSTY002"
// stdout = "7\n"
// exit = 0
//
// A dereference through a user `Deref` of a value that names no storage: `*make()`
// stars the `Lit` a call returns. rustc materialises the temporary and reads its
// pointee's `Copy` target. This build has no place for it, so it is refused by name
// — the same `BUSTY002` a `*mkb()` over a box's temporary gets.
// ---
struct Lit(i64);

impl std::ops::Deref for Lit {
    type Target = i64;

    fn deref(&self) -> &i64 {
        &self.0
    }
}

fn make() -> Lit {
    Lit(7)
}

fn main() {
    println!("{}", *make());
}
