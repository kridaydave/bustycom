// kind = "pass"
// stdout = "7\n127\n1023\n10\n"
// exit = 0
// ---
//
// A trait constant with a default is *provided*: an impl that says only how many
// bits it has leaves `SIG` and `MASK` out, and every read of them is the
// declaration's own initialiser with `Self` bound to the implementing type.
//
// The numbers are chosen so a wrong answer cannot print the right one. `SIG` is
// `BITS - 1`, and `MASK` is `(1 << SIG) - 1` — a default that reads another
// default, so a build that folded the second without binding `Self` to the
// impl's type prints a different number rather than the same one. Three
// spellings are read here: `Self::SIG` inside a provided body the impl inherits,
// `Seven::MASK` from outside, and `<Ten as Sizes>::MASK` for a second type whose
// `BITS` is 11. The second type is what proves the rows are keyed to the
// implementing type and not to whichever impl was registered first: 1023 is ten
// bits, not 127.
//
// Dropping the default at parse is the failure this pins from the other side:
// the two traits' constants then look like declarations with no body, so every
// omitting impl is refused `E0046` for a member rustc says it has.
// ---
trait Sizes {
    const BITS: u32;
    const SIG: u32 = Self::BITS - 1;
    const MASK: u32 = (1 << Self::SIG) - 1;

    fn sig(&self) -> u32 {
        Self::SIG
    }
}

struct Seven;

impl Sizes for Seven {
    const BITS: u32 = 8;
}

struct Ten;

impl Sizes for Ten {
    const BITS: u32 = 11;
}

fn main() {
    let seven = Seven;
    println!("{}", seven.sig());
    println!("{}", Seven::MASK);
    println!("{}", <Ten as Sizes>::MASK);
    println!("{}", <Ten as Sizes>::SIG);
}
