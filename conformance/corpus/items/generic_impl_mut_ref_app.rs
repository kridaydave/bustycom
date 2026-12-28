// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// A trait implemented for `&mut Wrap<W>` answers an obligation on the same
// exclusive borrow instantiated with a concrete argument. The generic impl's
// header names the reference through its instantiated template, while the
// obligation is an application behind the reference; matching only one of the
// two reference spellings left this bound unsatisfied.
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

trait Ser {
    fn serialize<S: Show>(&self, s: S) -> i32;
}

impl Ser for u8 {
    fn serialize<S: Show>(&self, _s: S) -> i32 {
        1
    }
}

fn outer<W>(w: &mut Wrap<W>) -> i32 {
    3u8.serialize(w)
}

fn main() {
    let mut w = Wrap { v: 1u8 };
    println!("{}", outer(&mut w));
}
