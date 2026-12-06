// kind = "refuse"
// code = "BUSTY002"
// stdout = "x\n"
// exit = 0
//
// A local trait and an impl for it: rustc accepts the pair, and the impl header is
// exactly what the coherence pass will register once `impl` items lower.
// ---
trait T {}
impl T for u8 {}
fn main() { println!("x"); }
