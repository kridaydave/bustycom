// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// a lifetime is one token tree for `tt`, so `$(<$lt:tt>)*` matches `<'a>` — the
// shape `serde`'s `impl_copy_clone!` takes with a generic argument.
// ---
macro_rules! mark { ($ty:ident $(<$lt:tt>)*) => { fn $ty() -> i64 { 7 } } }
mark!(widget<'a>);
fn main() { println!("{}", widget()); }
