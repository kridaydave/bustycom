// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `?` carries the position's type to its operand, so an associated function
// returning `Result<Self>` settles `Self` from `Vec::push`'s element type
// ---
trait ParseQuote {
    fn parse() -> Result<Self, ()>
    where
        Self: Sized;
}

struct A;

impl ParseQuote for A {
    fn parse() -> Result<Self, ()> {
        Ok(A)
    }
}

fn f() -> Result<(), ()> {
    let mut v: Vec<A> = Vec::new();
    v.push(ParseQuote::parse()?);
    println!("{}", v.len());
    Ok(())
}

fn main() {
    f().unwrap();
}
