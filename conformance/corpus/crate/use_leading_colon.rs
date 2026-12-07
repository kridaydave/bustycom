// kind = "error"
// code = "E0432"
//
// A leading `::` names an external crate, so `use ::a::f;` does not import this
// crate's own `a` — rustc reports an unresolved import (`E0432`), not a path that
// failed to resolve.
// ---
mod a {
    pub fn f() -> i32 {
        1
    }
}

use ::a::f;

fn main() {
    println!("{}", f());
}
