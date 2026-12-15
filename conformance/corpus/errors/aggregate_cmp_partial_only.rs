// kind = "error"
// code = "E0599"
//
// A type with `PartialOrd` written and `Ord` not written has no `cmp`: rustc's
// `E0599` names the method missing. The tuple case next door asks the same
// question of a shape the build gives no `impl` at all; this one asks it of a
// type the crate implemented, so a lookup that answered any `PartialOrd` type
// would compile it.
// ---
#[derive(PartialEq, PartialOrd)]
struct Soft(u8);

fn main() {
    let a = Soft(1);
    let b = Soft(2);
    println!("{:?}", a.cmp(&b));
}
