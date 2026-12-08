// A macro call written with braces whose body names a binding of the expansion:
// the inner macro must see the name as written, and the binding has to move with
// its rename, so the shape is refused rather than resolved to one of the two.
macro_rules! kv { (n) => { 1 }; ($i:ident) => { 2 }; }
macro_rules! outer { () => {{ let n = 5; let v = kv! { n }; v }}; }
fn main() { println!("{}", outer!()); }
