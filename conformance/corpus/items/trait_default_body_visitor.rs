// kind = "pass"
// stdout = "90 1009\na narrow|plain a wide|wide\ndone\n"
// exit = 0
//
// serde's `Visitor` is this shape: `expecting` is required and the `visit_*`
// methods are provided, so every `impl Visitor` in the ecosystem writes one method
// and inherits the rest. This build refused the declaration for its default body
// and then reported the required `expecting` as `E0407 … is not a member`, once per
// impl — 83 of the 352 E0407 lines serde_core raises are that one name.
//
// The row proves default and override apart by bytes rather than by the absence of
// an error: `visit_u8`'s default multiplies by ten (Narrow prints `90`) and Wide
// overrides it (prints `1009`), both bodies run through an associated type
// (`Self::Value`) and are reached through a generic `fn read<V: Vis>` with a bound,
// and the `Display` impls call the required `expecting` — whose body is
// `f.write_str(..)` as its tail expression, which is only a `fmt::Result` body if
// `Formatter::write_str` answers `fmt::Result` the way rustc's does.
// ---
use std::fmt;

struct ParseErr {
    at: u64,
}

trait Vis<'de>: Sized {
    type Value;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result;
    fn label(&self) -> &str {
        "plain"
    }
    fn visit_u8<E>(self, v: u8) -> Result<Self::Value, E>
    where
        E: fmt::Debug,
    {
        std::result::Result::Ok(self.keep(v as i64 * 10))
    }
    fn keep(&self, v: i64) -> Self::Value;
}

struct Narrow {
    pad: u64,
}

struct Wide {
    pad: u64,
}

impl<'de> Vis<'de> for Narrow {
    type Value = u8;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a narrow")
    }
    fn keep(&self, v: i64) -> u8 {
        v as u8
    }
}

impl<'de> Vis<'de> for Wide {
    type Value = i64;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a wide")
    }
    fn label(&self) -> &str {
        "wide"
    }
    fn keep(&self, v: i64) -> i64 {
        v
    }
    fn visit_u8<E>(self, v: u8) -> Result<Self::Value, E>
    where
        E: fmt::Debug,
    {
        std::result::Result::Ok(self.keep(v as i64 + 1000))
    }
}

impl fmt::Debug for ParseErr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "ParseErr({})", self.at)
    }
}

impl fmt::Display for Narrow {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.expecting(f);
        write!(f, "|{}", self.label())
    }
}

impl fmt::Display for Wide {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.expecting(f);
        write!(f, "|{}", self.label())
    }
}

fn read<'de, V: Vis<'de>>(v: V) -> i64
where
    V::Value: Into<i64>,
{
    let got = v.visit_u8::<ParseErr>(9);
    if got.is_ok() {
        got.unwrap().into()
    } else {
        -1
    }
}

fn main() {
    println!("{} {}", read(Narrow { pad: 1 }), read(Wide { pad: 2 }));
    println!("{} {}", Narrow { pad: 3 }, Wide { pad: 4 });
    println!("done");
}
