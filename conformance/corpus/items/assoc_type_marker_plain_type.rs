// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// A blanket impl for a bare parameter does not reach a type that declares no `Copy`
// impl, so the pair is not a conflict. rustc accepts it and so does this build.
// ---
trait Show {
    fn show(self) -> u32;
}

struct A {
    v: u32,
}

impl<T: Copy> Show for T {
    fn show(self) -> u32 {
        1
    }
}

impl Show for A {
    fn show(self) -> u32 {
        0
    }
}

fn main() {
    println!("{}", A { v: 1 }.show());
}
