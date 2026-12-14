// kind = "pass"
// stdout = "1\ntrue\n1\n2\n"
// exit = 0
//
// A crate's own `impl TryFrom<..> for X`, which is how proc-macro2 writes
// `impl TryFrom<char> for MixedUnit` in its literal escaper and how serde's
// derive tells a number that did not fit. The trait is a builtin here — no crate
// declares it — so a block's associated type was `E0437 type `Error` is not a
// member of trait `TryFrom``, and the whole impl was refused before a call could
// reach it.
//
// The two impls bind different `Error` types on purpose: the binding is what the
// block promises, and a fix that accepted one concrete type would have to name
// it. The calls read the `Ok` payload and the `Err` payload through a `match`,
// so a build that answered a placeholder type for either would print the wrong
// number rather than nothing.
// ---
use core::convert::TryFrom;

enum MixedUnit {
    Eof,
    Byte(u8),
}

impl TryFrom<char> for MixedUnit {
    type Error = ();

    fn try_from(c: char) -> Result<MixedUnit, ()> {
        if c == 'x' {
            Ok(MixedUnit::Byte(1))
        } else {
            Err(())
        }
    }
}

impl TryFrom<&str> for MixedUnit {
    type Error = u8;

    fn try_from(text: &str) -> Result<MixedUnit, u8> {
        if text == "eof" {
            Ok(MixedUnit::Eof)
        } else {
            Err(2)
        }
    }
}

fn main() {
    let first = MixedUnit::try_from('x');
    let answer = match first {
        Ok(unit) => match unit {
            MixedUnit::Byte(byte) => byte as u32,
            MixedUnit::Eof => 0,
        },
        Err(_error) => 9,
    };
    println!("{}", answer);

    println!("{}", MixedUnit::try_from('y').is_err());

    println!("{}", match MixedUnit::try_from("eof") {
        Ok(_unit) => 1,
        Err(code) => code,
    });

    println!("{}", match MixedUnit::try_from("nope") {
        Ok(_unit) => 1,
        Err(code) => code,
    });
}
