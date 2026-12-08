// kind = "error"
// code = "E0277"
//
// A supertrait obligation is on the type the impl is for, not on its parameter:
// `impl<T: Sealed> Enc for Wrap<T>` owes `Wrap<T>: Sealed`, which only an
// `impl Sealed for Wrap` can answer, and `T: Sealed` does not.
// ---
trait Sealed {
    fn seal(self) -> u32;
}

trait Enc: Sealed {
    fn enc(self) -> u32;
}

struct Wrap<T>(T);

impl<T: Sealed> Enc for Wrap<T> {
    fn enc(self) -> u32 {
        1
    }
}

fn main() {
    println!("{}", 1u32);
}
