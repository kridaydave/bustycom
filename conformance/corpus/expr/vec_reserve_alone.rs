// kind = "pass"
// stdout = "8\n"
// exit = 0
//
// `reserve` on its own. Nothing here pushes or indexes, so the capacity panic is
// the only one this module can need: a build whose `reserve` does not declare it
// fails to link here (`undefined reference to busty_panic_capacity`) instead of
// borrowing the declaration from a neighbouring `push`.
// ---
fn main() {
    let mut room: Vec<u32> = Vec::new();
    room.reserve(8);
    println!("{}", room.capacity());
}
