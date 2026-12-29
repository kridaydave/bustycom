// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A trait's associated function reached through a type parameter's bound, read as
// a value and handed to an impl whose `Self` is the callable: syn's `parse_str`
// writes this as `parse::Parser::parse_str(T::parse, s)` (lib.rs:1074), with `T:
// parse::Parse` named through the module and no `Parse` import in scope. Two
// things have to agree for the call to type: the bound's trait is in scope for
// its own parameter, and the impl's `T` is read from the function item's output
// (`Result<T, ()>`), not left empty. This build refused the value as BUSTY002
// ("using `T::parse` as a value (a function pointer) is not implemented in this
// build").
// ---
mod parse {
    pub trait Parse: Sized {
        fn parse(s: &str) -> Result<Self, ()>;
    }

    pub trait Parser: Sized {
        type Output;
        fn parse_str(self, s: &str) -> Result<Self::Output, ()>;
    }

    impl<F, T> Parser for F
    where
        F: FnOnce(&str) -> Result<T, ()>,
    {
        type Output = T;
        fn parse_str(self, s: &str) -> Result<T, ()> {
            self(s)
        }
    }
}

impl parse::Parse for u8 {
    fn parse(_s: &str) -> Result<u8, ()> {
        Ok(7)
    }
}

fn go<T: parse::Parse>(s: &str) -> Result<T, ()> {
    parse::Parser::parse_str(T::parse, s)
}

fn main() {
    match go::<u8>("ignored") {
        Ok(n) => println!("{}", n),
        Err(()) => println!("err"),
    }
}
