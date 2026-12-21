// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// The control: `thing.show()` answered `7` before the qualified spelling did, and it
// must keep answering it. The method lookup builds the instantiation from the method's
// provided parameters (`instance_of`), which is the same list the fix gives the
// qualified route — so the two spellings now agree by construction rather than by
// accident.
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
    println!("{}", thing.show());
}
