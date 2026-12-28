// kind = "pass"
// stdout = "7\n"
// exit = 0
// ---
// A method on a generic impl for `&mut Wrap<W>` is one candidate even though
// its reference-shaped self type is also a blanket head. Listing the same
// method through both paths made the call ambiguous, which rustc accepts.
struct Wrap<W> {
    v: W,
}

trait Show {
    fn show(self) -> i32;
}

impl<'a, W> Show for &'a mut Wrap<W> {
    fn show(self) -> i32 {
        7
    }
}

fn go<W>(w: &mut Wrap<W>) -> i32 {
    w.show()
}

fn main() {
    let mut w = Wrap { v: 1u8 };
    println!("{}", go(&mut w));
}
