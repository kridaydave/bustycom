// kind = "pass"
// stdout = "42\n24\n"
// exit = 0
//
// Three crates, and the wall is the middle one's image. `leaf` declares `X`,
// `inner` declares its own trait and implements it for `leaf::X`, and this
// program depends on both. `inner`'s `trait-method` records hang a method it
// defines on a type it does not: the providing crate is the authority for the
// method and `leaf` for the type, so the row names `leaf::X` and this build
// resolves that path through `leaf`'s own image.
//
// `plus` takes an `X` and returns a `u8`, so the same record's parameter list is
// spelled across the image boundary as well as its self type; `twice` is the
// plain self-type row. Both calls run `inner`'s bodies and both outputs are
// rustc's.
// ---
use inner::Twice;
use leaf::X;

fn main() {
    let x = X(21);
    println!("{}", x.twice());
    println!("{}", x.plus(X(3)));
}
