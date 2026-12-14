// kind = "error"
// code = "E0275"
//
// A blanket impl whose bound names the trait it implements answers every
// obligation by re-asking itself: `impl<T: Copy + Show> Show for T` reaches a
// `u8` and then asks its own parameter for `u8: Show`, which is the obligation it
// is answering. Nothing in the question ever becomes smaller, so rustc names the
// cycle — E0275, "overflow evaluating the requirement" — rather than saying the
// type implements nothing (E0277). This build recursed into the question and died
// on the stack, which is an abort rather than a diagnostic: the program below
// killed the compiler before it could report anything.
// ---
trait Show {
    fn show(&self) -> u32;
}

impl<T: Copy + Show> Show for T {
    fn show(&self) -> u32 {
        1
    }
}

fn take<T: Show>(x: T) -> u32 {
    x.show()
}

fn main() {
    println!("{}", take(5u8));
}
