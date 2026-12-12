// A `mod name;` a macro writes after the parse phase runs is read during expansion,
// beside the crate root — `serde`'s `crate_root!` emits `mod de;` this way.
macro_rules! decl { ($name:ident) => { mod $name; } }
decl!(generated);
pub fn main() { println!("{}", generated::value()); }
