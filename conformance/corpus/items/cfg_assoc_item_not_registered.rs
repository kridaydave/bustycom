// kind = "pass"
// stdout = "2 9\n"
// exit = 0
// ---
// A `#[cfg]` on an associated item decides whether the item is registered, and
// an item whose condition is false is never read: the arm below names a type
// that does not exist anywhere, so a build that keeps it refuses this program
// with `E0425 cannot find type ThisTypeDoesNotExist` even though rustc compiles
// it. That is `zmij`'s shape — one `type DecDigitsType` binding per target, the
// aarch64 one naming `uint16x8_t` — where keeping the off arm registers a
// binding this build cannot type and a second binding of a name the trait
// declares once.
//
// `any()` is false and `all()` holds on every host, so both arms are the same
// program on x86_64 and aarch64 and the case proves the same thing on either.
trait Limb {
    type Pick;
}

struct S;

impl Limb for S {
    #[cfg(any())]
    type Pick = ThisTypeDoesNotExist;
    #[cfg(all())]
    type Pick = u16;
}

fn main() {
    let v: <S as Limb>::Pick = 9;
    println!("{} {}", core::mem::size_of::<u16>(), v);
}
