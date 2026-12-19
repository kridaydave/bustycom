// kind = "pass"
// stdout = "bumped=7 start=4\nfn=4\nshared=9\n"
// exit = 0
// ---
// A `type` alias names the type it stands for, so the associated items a path
// through it reaches are that type's: `Alias::new`, `Alias::START` and
// `Alias::new` used as a function item are `Counter`'s own. quote 1.0.47 writes
// this shape at `runtime.rs:248,263` (`TokenStream::new()` through
// `pub type TokenStream = proc_macro2::TokenStream;`), `:415`
// (`Span::call_site` through the same kind of alias) and inside the `quote!`
// bodies that reach `__private::TokenStream::new()` in the *dependent* crate.
use std::sync::Arc;

pub struct Counter {
    n: u32,
}

impl Counter {
    pub const START: u32 = 4;

    pub fn new() -> Counter {
        Counter { n: Counter::START }
    }

    pub fn bump(&mut self, by: u32) -> u32 {
        self.n += by;
        self.n
    }
}

pub type Alias = Counter;
pub type Shared = Arc<u8>;

fn main() {
    let mut c: Alias = Alias::new();
    println!("bumped={} start={}", c.bump(3), Alias::START);
    let f = Alias::new;
    println!("fn={}", f().bump(0));
    let one: Shared = Shared::new(9);
    println!("shared={}", *one);
}
