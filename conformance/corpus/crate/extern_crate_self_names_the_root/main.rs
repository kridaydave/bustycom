// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `extern crate self as me;` binds this crate's own root under a name, so `me::inner::S`
// is a path the crate already answers. `syn` writes it at its own crate root and every
// `Token![…]` it expands inside itself is a `syn::token::…` path through it.
// ---
extern crate self as me;

mod inner {
    pub struct S {
        pub v: u8,
    }
}

fn make() -> me::inner::S {
    me::inner::S { v: 7 }
}

fn main() {
    println!("{}", make().v);
}
