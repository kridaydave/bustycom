// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// The same declaration's body reached through a trait object: the vtable row is the
// provided body instantiated at the concrete type, which is the path that already worked
// and the one the qualified fix has to agree with.
// ---
struct Thing;

trait Show {
    fn show(&self) -> u8 {
        7
    }
}

impl Show for Thing {}

fn main() {
    let thing = Thing;
    let shown: &dyn Show = &thing;
    println!("{}", shown.show());
}
