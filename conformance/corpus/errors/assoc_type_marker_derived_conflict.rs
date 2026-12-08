// kind = "error"
// code = "E0119"
//
// The same pair with `#[derive(Copy)]` on the concrete type: now the blanket impl
// reaches it, and rustc and this build both refuse the two impls as conflicting.
// ---
trait Show {
    fn show(self) -> u32;
}

#[derive(Copy, Clone)]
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
    println!("{}", 1u32);
}
