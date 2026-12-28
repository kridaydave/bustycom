// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// an associated function of a trait with a blanket impl beside a concrete impl
// settles Self from the expected `Result<Self, E>`, choosing the impl whose
// bounds hold
// ---
#[derive(Debug)]
struct Error;

type Result<T> = core::result::Result<T, Error>;

trait Parse {
    fn parse(x: u8) -> Result<Self>
    where
        Self: Sized;
}

trait ParseQuote: Sized {
    fn parse(x: u8) -> Result<Self>;
}

impl<T: Parse> ParseQuote for T {
    fn parse(x: u8) -> Result<Self> {
        <T as Parse>::parse(x)
    }
}

struct Attribute;

impl ParseQuote for Attribute {
    fn parse(x: u8) -> Result<Self> {
        Ok(Attribute)
    }
}

fn f() -> Result<()> {
    let mut attrs: Vec<Attribute> = Vec::new();
    attrs.push(ParseQuote::parse(0)?);
    println!("{}", attrs.len());
    Ok(())
}

fn main() {
    f().unwrap();
}
