// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// An obligation answered by a generic impl: `impl<T: Sealed> Enc for Wrap<T>` owes
// `Wrap<T>: Sealed`, which `impl<T: Sealed> Sealed for Wrap<T>` answers by carrying
// the obligation back to the bound both sides wrote. rustc accepts this shape and
// this build does too.
// ---
trait Sealed {
    fn s(self) -> u32;
}

trait Enc: Sealed {
    fn e(self) -> u32;
}

struct Wrap<T> {
    v: T,
}

impl<T: Sealed> Sealed for Wrap<T> {
    fn s(self) -> u32 {
        9
    }
}

impl<T: Sealed> Enc for Wrap<T> {
    fn e(self) -> u32 {
        self.s()
    }
}

struct A {
    w: u32,
}

impl Sealed for A {
    fn s(self) -> u32 {
        2
    }
}

fn main() {
    println!("{}", Wrap { v: A { w: 1 } }.e());
}
