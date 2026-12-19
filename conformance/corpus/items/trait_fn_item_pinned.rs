// kind = "pass"
// stdout = "5 7\n"
// exit = 0
// ---
// An associated function of a *trait* read as a value, at the type the position
// names. `Into::into` and `From::from` are prelude names whose trait writes one
// function per implementing type, so the binding's `fn(u8) -> Wrapper` is the only
// place `Self` is said: `Self` is `u8` and `From<u8>`'s argument is `Wrapper`. The
// body the address names is the impl's own `from` — `Into` has no body, it is
// `From` read backwards — so a value built from either spelling is the same
// function, and the two numbers are what it computes.
//
// Both spellings are here because they are two names in the prelude with no `use`
// to bind either: the qualifier resolves the way a call's `Clone::clone(&s)` does.
struct Wrapper(u64);

impl From<u8> for Wrapper {
    fn from(v: u8) -> Wrapper {
        Wrapper(v as u64)
    }
}

fn main() {
    let into: fn(u8) -> Wrapper = Into::into;
    let from: fn(u8) -> Wrapper = From::from;
    println!("{} {}", into(5).0, from(7).0);
}
