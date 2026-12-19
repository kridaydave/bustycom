// kind = "pass"
// stdout = "7 1\n"
// exit = 0
//
// A *provided* constant of a dependency's trait is a value a dependent reads: the
// declaration gives it a body, an `impl` here may leave it out, and
// `<S as Flags>::WIDTH` is the number the declaring crate wrote.
//
// The image carried no associated constants on a trait, so the read was `E0599`
// "no associated function or constant named `WIDTH`" — a refusal of a name the
// trait does declare. The value crosses as the scalar the declaration folded to.
// ---
struct S;

impl helper::Flags for S {
    fn bits(&self) -> u64 {
        1
    }
}

fn main() {
    println!("{} {}", <S as helper::Flags>::WIDTH, helper::Flags::bits(&S));
}
