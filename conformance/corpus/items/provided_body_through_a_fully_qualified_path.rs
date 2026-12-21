// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// The same call written `<Thing as Show>::show(&thing)`: the fully-qualified spelling
// reaches the same dispatcher, so it took the same empty instantiation and died in the
// linker the same way.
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
    println!("{}", <Thing as Show>::show(&thing));
}
