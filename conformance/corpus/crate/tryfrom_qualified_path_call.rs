// kind = "pass"
// stdout = "narrowed 30\nnarrowed: overflow\nwrapper refused: negative\nok\nerr\n"
// exit = 0
//
// The fully-qualified spelling of a conversion: `<u8 as TryFrom<i64>>::try_from(v)`
// is rustc's `impl TryFrom<i64> for u8` named outright, and it is the spelling
// clap_builder's value parser writes. This build refused the whole path —
// `the path `< i32 as TryFrom < i64 > > :: try_from` is not implemented` — because
// the trait a qualified path names may write its own generic arguments and nothing
// read them; with no `use` in scope the trait also had no row yet, and a qualified
// path in call position dispatched nothing at all.
//
// Five lines separate the three questions: a `u8` that fits, a `u8` that does not,
// a *declared* `impl TryFrom<i64> for Wrapper` reached through the same path, and
// then the path inside a body bounded `T: TryFrom<i64>` — where the `Self` is the
// parameter and the answer is whichever impl the instantiation names. The `Err`
// payload of the `Wrapper` line is the impl's own `&'static str`, so a build that
// answered with the integer machinery's error type fails here on the type.
// ---
use std::convert::TryFrom;

struct Wrapper(i64);

impl TryFrom<i64> for Wrapper {
    type Error = &'static str;
    fn try_from(v: i64) -> Result<Wrapper, &'static str> {
        if v < 0 {
            return Err("negative");
        }
        Ok(Wrapper(v))
    }
}

fn convert<T: TryFrom<i64>>(v: i64) -> &'static str
where
    T::Error: std::fmt::Debug,
{
    match <T as TryFrom<i64>>::try_from(v) {
        Ok(_) => "ok",
        Err(_) => "err",
    }
}

fn main() {
    match <u8 as TryFrom<i64>>::try_from(30) {
        Ok(v) => println!("narrowed {}", v),
        Err(_) => println!("narrowed: overflow"),
    }
    match <u8 as TryFrom<i64>>::try_from(300) {
        Ok(v) => println!("narrowed {}", v),
        Err(_) => println!("narrowed: overflow"),
    }
    match <Wrapper as TryFrom<i64>>::try_from(-2i64) {
        Ok(w) => println!("wrapper {}", w.0),
        Err(reason) => println!("wrapper refused: {}", reason),
    }
    println!("{}", convert::<u8>(7));
    println!("{}", convert::<u8>(300));
}
