// kind = "error"
// code = "E0277"
//
// The value of an `Index` output with no size: `v[0]` lowers to
// `Index::index(&v, 0)`, whose type is `&Self::Output`, and `let s = v[0]` asks
// for the `str` itself. rustc refuses it (`E0277`, "doesn't have a size known at
// compile-time"), and this build read the two words of the reference's pair out
// of the wrong shape — a program that printed a wrong length and then segfaulted.
// The read is the reference the call answered with; a position that wants a
// value has nothing to hold.
// ---
use std::ops::Index;

struct Words(Vec<&'static str>);

impl Index<usize> for Words {
    type Output = str;

    fn index(&self, at: usize) -> &str {
        self.0[at]
    }
}

fn main() {
    let w = Words(vec!["alpha", "beta"]);
    let value = w[0];
    println!("{}", value);
}
