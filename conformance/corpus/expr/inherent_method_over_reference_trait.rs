// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// `b.parse()` with `b: Buf` and `Parser` in scope: rustc's first probe step holds
// the pointee's inherent `parse<T>(&self)` and the trait's `parse(self, n)` for
// `&Buf`, and the inherent method wins that step. The lookup answered the trait's
// method first and refused the call with one argument missing.
// ---
struct Pound;

trait Parse: Sized {
    fn parse(input: &Buf) -> Result<Self, ()>;
}
impl Parse for Pound {
    fn parse(_input: &Buf) -> Result<Self, ()> { Ok(Pound) }
}

struct Buf;
impl Buf {
    fn parse<T: Parse>(&self) -> Result<T, ()> { T::parse(self) }
}

trait Parser: Sized {
    type Output;
    fn parse(self, n: u32) -> Result<Self::Output, ()>;
}
impl Parser for &Buf {
    type Output = u8;
    fn parse(self, _n: u32) -> Result<u8, ()> { Ok(3) }
}

fn main() {
    let b = Buf;
    let _p: Pound = b.parse().unwrap();
    println!("ok");
}
