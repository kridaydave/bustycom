// kind = "pass"
// stdout = "16\n32\n65535\n53\n1\n"
// exit = 0
// ---
//
// `<$ty>::CONST` as a macro argument: the qualified spelling with no trait named,
// which `syn` reads in a constant's initialiser and the body parser now reads in
// the token list a macro call is written with. The arguments are the positions a
// builtin macro parses them in — `println!`'s value list, `assert_eq!`'s operands
// (a build that read `<u8>::BITS` as anything but 8 aborts the program) and
// `format!`'s argument beside its template — and the alias says the read is by the
// type the qualifier denotes, not by the spelling `u16`. `<Point>::IDENT` is the
// same tree with nothing in the table to answer it: the constant is the type's own,
// the read `Point::IDENT` makes, and a build that treats "no trait named" as a
// missing trait refuses a program rustc compiles.
type Mask = u16;

struct Point;
impl Point {
    const IDENT: u32 = 1;
}

fn main() {
    println!("{}", <u16>::BITS);
    println!("{}", <u32>::BITS);
    assert_eq!(<u8>::BITS, 8);
    println!("{}", format!("{}", <Mask>::MAX));
    println!("{}", <f64>::MANTISSA_DIGITS);
    println!("{}", <Point>::IDENT);
}
