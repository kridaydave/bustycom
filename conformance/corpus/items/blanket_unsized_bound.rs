// kind = "pass"
// stdout = "20\n70\n"
// exit = 0
//
// A blanket impl over a `?Sized` parameter, `impl<T: ?Sized + A> B for T`, and
// two receivers: a `&str` literal and a `u32`. The lookup finds the impl in both
// cases; the two rows are about what happens *after* it is found. The receiver
// is matched at the type the impl is written for (`str`), and the instantiation
// has to record that same type — recording `&str` instead asks the impl's own
// bound `T: A` of a type the impl was never written for, which is `E0277` on a
// program rustc runs. The `u32` row is the control: a `Sized` receiver settles
// the same way and must keep working.
//
// `self.a() * 10` and `*self` give 20 and 70, neither of which the other row
// could print. `d4` of the heck blind-spot set is this shape.
// ---
trait A {
    fn a(&self) -> u32;
}

trait B {
    fn b(&self) -> u32;
}

impl<T: ?Sized + A> B for T {
    fn b(&self) -> u32 {
        self.a() * 10
    }
}

impl A for str {
    fn a(&self) -> u32 {
        self.len() as u32
    }
}

impl A for u32 {
    fn a(&self) -> u32 {
        *self
    }
}

fn main() {
    println!("{}", "xy".b());
    println!("{}", 7u32.b());
}
