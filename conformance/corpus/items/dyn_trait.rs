// kind = "refuse"
// code = "BUSTY002"
// stdout = "x\n"
// exit = 0
//
// A `dyn Trait` object is a new object layout (a vtable and a data pointer), which
// this build does not have: refused by name rather than given a layout no other
// pass agrees with.
// ---
trait Show {
    fn show(&self) -> i64;
}

fn render(value: &dyn Show) -> i64 {
    value.show()
}

fn main() {
    println!("x");
}
