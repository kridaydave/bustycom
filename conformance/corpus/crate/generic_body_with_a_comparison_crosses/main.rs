// kind = "pass"
// stdout = "11 0 11\n"
// exit = 0
//
// A generic body whose **condition is a comparison**, called across a crate
// boundary. `if n > 5` inside a generic function used to be withheld (`an rvalue of
// shape binary (only a use of a value is carried)`), and since a branch's condition
// is a comparison in nearly every body a real crate writes, that was the wall that
// made the block vocabulary carry almost nothing.
//
// Both operand shapes are here in one shape of body: a local against an integer
// constant (`n > 5`) and a local against a local (`a > b`).
// ---
fn main() {
    println!("{} {} {}", helper::above(9, 3u8), helper::above(1, 3u8), helper::larger(3, 2, 3u8));
}
