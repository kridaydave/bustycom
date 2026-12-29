// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// substituting a generic parameter inside a fn pointer's Result return type
// yields the instantiated Result rather than the open application
// ---
type Result<T> = core::result::Result<T, Error>;
struct Error;
struct Field(i32);
struct PB;
struct Punctuated<T>(T);
impl<T> Punctuated<T> {
    fn parse_terminated_with<'a>(_input: &'a PB, parser: fn(&'a PB) -> Result<T>) -> Result<Self> {
        match parser(_input) {
            Ok(value) => Ok(Punctuated(value)),
            Err(error) => Err(error),
        }
    }
}
fn parse_terminated<'a, T>(input: &'a PB, parser: fn(&'a PB) -> Result<T>) -> Result<Punctuated<T>> {
    Punctuated::parse_terminated_with(input, parser)
}
fn main() {
    let pb = PB;
    match parse_terminated::<Field>(&pb, |_| Ok(Field(4))) {
        Ok(out) => println!("{}", out.0 .0),
        Err(_) => println!("0"),
    }
}
