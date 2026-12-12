// kind = "error"
// code = "E0071"
//
// A struct literal whose path names a type that is not a struct, variant or
// union — here an alias of `u8`, so the path reaches the type namespace and
// stops there. rustc names the type it found ("expected struct, variant or
// union type, found `u8`") under E0071, a different code from the E0574 it
// gives a name that is a module or a function. The alias is expanded first, so
// an alias of an enum answers with the enum's own name in the same sentence,
// and an alias of a struct is that struct's literal rather than an error.
// ---
mod m {
    pub type P = u8;
}

use m::P;

fn main() {
    let x = P { };
    println!("{}", x);
}
