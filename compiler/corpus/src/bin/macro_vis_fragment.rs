// The `vis` fragment specifier matches a visibility qualifier — and the *empty*
// visibility too: `$v:vis` in front of a private item binds nothing at all. A
// `vis` may therefore match no tokens, which is why rustc allows only a `,`, an
// ident or a type after it in a matcher, and this program pins the three
// spellings a public shim puts in front of the item it writes: `pub`,
// `pub(crate)` and nothing.
macro_rules! declare {
    ($v:vis struct $name:ident { v: i64 }) => { $v struct $name { v: i64 } };
}
macro_rules! name_it {
    ($v:vis $name:ident) => { $v fn $name() -> i64 { 3 } };
}
declare!(pub struct Open { v: i64 });
declare!(pub(crate) struct Shared { v: i64 });
declare!(struct Closed { v: i64 });
name_it!(pub(crate) three);
name_it!(four);
pub fn main() {
    let total = Open { v: 4 }.v + Shared { v: 5 }.v + Closed { v: 6 }.v + three() + four();
    println!("{}", total);
}
