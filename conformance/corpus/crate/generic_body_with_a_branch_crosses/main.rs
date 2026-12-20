// kind = "pass"
// stdout = "11 0\n"
// exit = 0
//
// A generic body with a **branch**, called across a crate boundary. A body of more
// than one block used to be withheld (`a body of 3 blocks (only one block is
// carried)`), which is the wall `zmij`'s `Buffer::format` stops at; the side file
// now spells blocks, the switch that selects between them, and the jump to the
// block control converges on.
//
// The arms call methods a **declared bound** promised (`v.flag()`, `v.yes()`,
// `v.no()`), so this also pins that a bound call inside a branching body crosses
// with the block structure around it.
// ---
fn main() {
    println!("{} {}", helper::choose(11u8), helper::choose(3u8));
}
