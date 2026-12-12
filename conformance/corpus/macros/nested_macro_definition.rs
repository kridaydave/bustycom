// kind = "pass"
// stdout = "5\n7\n"
// exit = 0
//
// A macro whose transcriber writes another `macro_rules!`: the inner macro's
// `$e` belongs to the inner definition, not to `install!`, so it survives the
// outer expansion and binds when `tri!` is called. `serde`'s `crate_root!`
// writes its `tri!` exactly this way.
//
// `$crate` in a transcriber is the defining crate's own root: `root!` names
// `$crate::vals::seven`, which is `crate::vals::seven` here.
// ---
macro_rules! install {
    () => {
        macro_rules! tri { ($e:expr) => { $e } }
    };
}
install!();
mod vals {
    pub fn seven() -> i64 { 7 }
}
macro_rules! root { () => { $crate::vals::seven() } }
fn main() {
    println!("{}", tri!(5));
    println!("{}", root!());
}
