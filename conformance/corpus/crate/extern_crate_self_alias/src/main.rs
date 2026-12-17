// kind = "pass"
// stdout = "8\n7\n"
// exit = 0
// notes = "`extern crate self as syn;` is what `syn`'s `lib.rs` writes, and this case pins the two paths it makes reachable: a nested module's `use mid::parse::Token;` and a call written `mid::…` in a body. Both resolve to this crate's own root, so `tick(&Token { n: 7 })` runs the function declared three lines above it"
//
// Without the alias the crate cannot name itself: `mid::` is not a name of this
// crate from inside it, which is why the item exists in `syn` at all.
// ---
extern crate self as mid;

pub mod parse {
    pub struct Token {
        pub n: u8,
    }
}

mod scan_expr {
    use mid::parse::Token;

    pub fn tick(t: Token) -> u8 {
        t.n + 1
    }
}

fn main() {
    println!("{}", mid::scan_expr::tick(mid::parse::Token { n: 7 }));
    println!("{}", mid::parse::Token { n: 7 }.n);
}
