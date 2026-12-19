// kind = "pass"
// stdout = "true [provided string was not `true` or `false`] [ParseBoolError]\n"
// exit = 0
//
// `bool`'s `FromStr`, and the error it answers with. rustc reads exactly `true`
// and `false` — `True` is the error and not a spelling of `true` — and its
// `Display` is the sentence while its `Debug` is the type's own name, which is
// the pair a crate that carries the value in an enum prints.
// ---
use std::str::ParseBoolError;

fn main() {
    let good: Result<bool, ParseBoolError> = "true".parse();
    let bad: Result<bool, ParseBoolError> = "True".parse();
    let value = match good {
        Ok(found) => found,
        Err(_) => false,
    };
    match bad {
        Ok(_) => println!("{} ok", value),
        Err(error) => println!("{} [{}] [{:?}]", value, error, error),
    }
}
