// kind = "pass"
// stdout = "x\nhello\nworld\nkept\n5\n"
// exit = 0
//
// The blanket `impl<T, U> TryFrom<U> for T where U: Into<T>`: a conversion that
// cannot fail answers `Ok`, and its error type is the empty enum
// `core::convert::Infallible`, so a `match` over the `Result` has an `Err` arm
// nothing reaches and `unwrap` is a plain unwrap.
//
// Every line reads a `Result` whose `Err` the annotation names, so a build that
// answered `Result<T, ()>` fails here on the type rather than on the value. The
// `String::try_from(..)` lines are the associated-function spelling, the
// `.try_into()` lines the method spelling, and the `Cow` line is the shape
// serde's own code writes (`Cow::Borrowed(x.into())` through `From`):
// `Cow::<str>::from("kept")` is a `From` conversion whose `try_into` is the
// blanket with `Infallible` behind it.
// ---
use core::convert::Infallible;
use core::convert::TryFrom;

fn main() {
    let back: Result<String, Infallible> = String::try_from("x");
    match back {
        Ok(value) => println!("{}", value),
        Err(_error) => println!("unreachable"),
    }

    let unwrapped: String = String::try_from("hello").unwrap();
    println!("{}", unwrapped);

    let through: String = "world".try_into().unwrap();
    println!("{}", through);

    let kept: Result<String, Infallible> = String::from("kept").try_into();
    println!("{}", kept.unwrap());

    let widened: Result<u64, Infallible> = 5u32.try_into();
    println!("{}", widened.unwrap());
}
