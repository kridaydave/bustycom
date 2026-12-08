// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// A blanket impl for a bare parameter beside a concrete impl, told apart by the
// marker the blanket declares: `impl<T: Copy> Show for T` does not reach `Owned`,
// which owns a `String`, so the two do not conflict. rustc accepts this pair and
// this build does too.
// ---
trait Show {
    fn show(self) -> u32;
}

struct Owned(String);

impl<T: Copy> Show for T {
    fn show(self) -> u32 {
        1
    }
}

impl Show for Owned {
    fn show(self) -> u32 {
        0
    }
}

fn main() {
    println!("{}", Owned(String::from("x")).show());
}
