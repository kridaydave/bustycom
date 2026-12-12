// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// the `item` fragment specifier takes a whole item and hands it back: a braced
// `struct` with a field, and a `macro_rules!` definition carrying its own arms.
// A macro that forwards a definition — `anyhow`'s `__ensure!` — is this shape.
// ---
macro_rules! keep { ($item:item) => { $item } }
keep!(struct S { v: i64 });
keep!(macro_rules! three { () => { 3 } });
fn main() {
    let s = S { v: 4 };
    println!("{}", s.v + three!());
}
