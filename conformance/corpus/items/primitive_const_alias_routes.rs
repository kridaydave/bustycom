// kind = "pass"
// stdout = "16\n16\n8\n16\n0 255\n0.00000011920929 24\n16\n16\n"
// exit = 0
// ---
//
// A primitive's own constants, read four ways: the primitive's spelling
// (`u16::BITS`), a type alias in this module (`Mask::BITS`), an alias a `use`
// brought in (`Word::BITS`), and a qualified path (`<Mask>::BITS`, in a `const`
// initialiser because this build's fast body parser does not read a `<` that
// starts an expression). All four are one table read by the type, so all four print
// the number rustc prints; a build that answers the direct spelling from one
// table and the alias from another fails the line the alias is on.
//
// `MIN`/`MAX` and the float family are here because they share that table, and
// the alias is read in the two positions that fold *before* a body is checked —
// a `const` initialiser and an array length — which are where the same question
// is asked by a different phase.
type Mask = u16;
type Real = f32;

mod inner {
    pub type Word = u8;
}
use inner::Word;

const WIDTH: u32 = Mask::BITS;
const QUALIFIED: u32 = <Mask>::BITS;

struct Sized {
    bytes: [u8; Mask::BITS as usize],
}

fn main() {
    println!("{}", u16::BITS);
    println!("{}", Mask::BITS);
    println!("{}", Word::BITS);
    println!("{}", WIDTH);
    println!("{} {}", Word::MIN, Word::MAX);
    println!("{} {}", Real::EPSILON, Real::MANTISSA_DIGITS);
    println!("{}", core::mem::size_of::<Sized>());
    println!("{}", QUALIFIED);
}
