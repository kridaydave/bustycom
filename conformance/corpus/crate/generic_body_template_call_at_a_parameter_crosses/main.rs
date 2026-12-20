// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// The other side of the same record: the type argument the callee is instantiated
// at is one of the body's **own parameters** (`identity::<T>`), so the dependent
// substitutes its instantiation's argument into it before minting the clone.
//
// Written as its own case because the substitution is the part that can go wrong
// silently: a record that carried the parameter through unmapped would compile a
// call at the wrong type.
// ---
fn main() {
    println!("{}", helper::relay(5u64));
}
