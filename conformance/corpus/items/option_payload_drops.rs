// kind = "pass"
// stdout = "drop payload\nafter\n"
// exit = 0
//
// An `Option` owns whatever its payload owns. `Some(value)` releases `value` at
// the end of the binding's scope — an option's own layout has no glue, so the
// payload is what has to run — and `None` releases nothing.
// ---
struct D(&'static str);

impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    {
        let some: Option<D> = Some(D("payload"));
        let _ = 1;
    }
    {
        let none: Option<D> = None;
        let _ = 2;
    }
    println!("after");
}
