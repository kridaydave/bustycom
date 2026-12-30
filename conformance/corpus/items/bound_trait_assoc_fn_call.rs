// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A trait's associated function called through a type parameter's bound, and
// the bound re-entered from a blanket impl (`syn`'s
// `ParseBuffer::parse<T: Parse>` calling `T::parse(self)` and its
// `impl<T: Parse> Parse for Box<T>`): the call resolves through the declaring
// trait instead of a same-named method in scope, and at instantiation through
// the concrete impl for a boxed type. This build reported E0061 on the call and
// then BUSTY001 with an unresolved vtable call in the blanket impl's body.
// ---
struct ParseBuffer;
pub type ParseStream<'a> = &'a ParseBuffer;
trait Parse: Sized { fn parse(input: ParseStream) -> Result<Self, ()>; }
struct Num(u8);
impl Parse for Num { fn parse(_i: ParseStream) -> Result<Self, ()> { Ok(Num(7)) } }
impl<T: Parse> Parse for Box<T> { fn parse(i: ParseStream) -> Result<Self, ()> { Ok(Box::new(T::parse(i)?)) } }
impl ParseBuffer { pub fn parse<T: Parse>(&self) -> Result<T, ()> { T::parse(self) } }
fn main() {
    let b = ParseBuffer;
    let x = b.parse::<Box<Num>>().unwrap();
    println!("{}", x.0);
}
