// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// The other side of the method-call record: a method that declares **no**
// parameters of its own, so the record carries no type arguments and the callee is
// the row itself.
//
// Written separately because the two paths through the record differ — one mints an
// instantiation, the other does not — and a fix that carried one and not the other
// would show here.
// ---
fn main() {
    let pair = helper::Pair(3);
    println!("{}", helper::scaled(&pair, 1u8));
}
