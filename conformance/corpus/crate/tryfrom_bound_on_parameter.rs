// kind = "pass"
// stdout = "does not fit\nfits\nfits\ndoes not fit\n"
// exit = 0
//
// A bound on `TryFrom` written on a generic parameter, and the projection
// `<T as TryFrom<i64>>::Error` named in the same `where` clause. The two lines
// this build used to refuse with `E0405 cannot find trait TryFrom in this scope`:
// `TryFrom` is a name rustc's prelude carries, but it was a row no bound
// materialised, so the trait a bound named did not exist and the projection had
// nothing to answer through.
//
// The values are what makes this a conversion rather than a name: `u16` has no
// `u16` above 65535 and `i8` has none below -128, rustc's own narrowing bounds,
// and the two `does not fit` lines are those two refusals at run time. Each is
// answered by the integer matrix's `TryFrom` pairs (`impl TryFrom<i64> for u16`,
// `impl TryFrom<i64> for i8`) rather than by the blanket over `From`, which
// converts only the lossless the other way — `errors/from_narrowing_refused.rs`
// holds that side of the same line.
//
// `conformance/corpus/crate/std_convert_tryfrom_blanket.rs` is the concrete
// spelling of the blanket; this case is the generic one, where the answer arrives
// only after a parameter's bound has been asked.
// ---
use std::convert::TryFrom;

fn describe<T>(raw: i64) -> &'static str
where
    T: TryFrom<i64>,
    <T as TryFrom<i64>>::Error: std::fmt::Debug,
{
    match T::try_from(raw) {
        Ok(_) => "fits",
        Err(_) => "does not fit",
    }
}

fn main() {
    println!("{}", describe::<u16>(70000));
    println!("{}", describe::<u16>(300));
    println!("{}", describe::<i8>(-128));
    println!("{}", describe::<i8>(-129));
}
