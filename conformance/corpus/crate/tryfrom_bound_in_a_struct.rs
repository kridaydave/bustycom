// kind = "pass"
// stdout = "parsed 7\nrefused does not fit\nrefused out of range\nparsed -3\n"
// exit = 0
//
// The shape clap's `RangedI64ValueParser` is written in: a struct whose parameter
// carries a `TryFrom<i64>` bound, an `impl` block bounded by the same trait, and a
// `T::Error: Debug` where clause — the three places one bound has to be read from
// before a value can be converted at all. `clap_builder`'s value parser refuses on
// the first of them, `E0405 cannot find trait TryFrom in this scope`.
//
// The four lines separate the two different refusals the parser can make and keep
// them in the order they are decided: `7` passes the range and fits a `u8`, `300`
// is inside `0..=1000` and does not fit, `2000` fails the range before the
// conversion is asked, and `-3` fits an `i32` with room to spare. A build that
// asked the conversion before the range would answer `does not fit` for `2000`.
// `PhantomData<T>` is what makes the parameter used rather than an unused one.
// ---
use std::fmt::Debug;
use std::marker::PhantomData;

struct RangedI64ValueParser<T: TryFrom<i64>> {
    bounds: (i64, i64),
    target: PhantomData<T>,
}

impl<T: TryFrom<i64>> RangedI64ValueParser<T>
where
    T::Error: Debug,
{
    fn new(low: i64, high: i64) -> Self {
        RangedI64ValueParser { bounds: (low, high), target: PhantomData }
    }

    fn parse(&self, raw: i64) -> Result<T, &str> {
        if raw < self.bounds.0 || raw > self.bounds.1 {
            return Err("out of range");
        }
        match T::try_from(raw) {
            Ok(value) => Ok(value),
            Err(_) => Err("does not fit"),
        }
    }
}

fn main() {
    let byte_parser: RangedI64ValueParser<u8> = RangedI64ValueParser::new(0, 1000);
    match byte_parser.parse(7) {
        Ok(value) => println!("parsed {}", value),
        Err(reason) => println!("refused {}", reason),
    }
    match byte_parser.parse(300) {
        Ok(value) => println!("parsed {}", value),
        Err(reason) => println!("refused {}", reason),
    }
    match byte_parser.parse(2000) {
        Ok(value) => println!("parsed {}", value),
        Err(reason) => println!("refused {}", reason),
    }
    let word_parser: RangedI64ValueParser<i32> = RangedI64ValueParser::new(-5, 5);
    match word_parser.parse(-3) {
        Ok(value) => println!("parsed {}", value),
        Err(reason) => println!("refused {}", reason),
    }
}
