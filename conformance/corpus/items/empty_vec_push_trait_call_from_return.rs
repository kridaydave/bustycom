// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// an unannotated `Vec::new()` local takes its element from the function's
// return type before a `push` argument is checked
// ---
#[derive(Debug)]
struct Error;
type Result<T> = core::result::Result<T, Error>;
trait Parse { fn parse(x: u8) -> Result<Self> where Self: Sized; }
trait ParseQuote: Sized { fn parse(x: u8) -> Result<Self>; }
impl<T: Parse> ParseQuote for T { fn parse(x: u8) -> Result<Self> { <T as Parse>::parse(x) } }
struct Attribute;
impl ParseQuote for Attribute { fn parse(x: u8) -> Result<Self> { Ok(Attribute) } }
impl ParseQuote for Vec<Attribute> {
    fn parse(x: u8) -> Result<Self> {
        let mut attrs = Vec::new();
        while x > 0 {
            attrs.push(ParseQuote::parse(x)?);
            break;
        }
        Ok(attrs)
    }
}
fn main() { let r: Result<Vec<Attribute>> = ParseQuote::parse(1); let v = r.unwrap(); println!("{}", v.len()); }
