// kind = "pass"
// stdout = "3 4\n"
// exit = 0
//
// The second shape of the same row: a bare `return` inside an arm where the
// returned value is a local bound in the body (`let x = a;`) rather than the
// parameter itself.
//
// Written as its own case because the bare `return` and the two-local form arrive
// by one sentence (`an operand that is not a value read out of a local`): a fix
// that closed one and not the other would show here, and that would mean they were
// two mechanisms wearing one sentence.
// ---
fn main() {
    println!("{} {}", helper::pick_pair(true, 3u8, 4u8), helper::pick_pair(false, 3u8, 4u8));
}
