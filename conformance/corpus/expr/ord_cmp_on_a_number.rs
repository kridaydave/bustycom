// kind = "pass"
// stdout = "Less\nEqual\nGreater\nLess\n9 5\ntrue false Less\n"
// exit = 0
//
// `Ord::cmp` on an integer receiver: rustc's `1u8.cmp(&2u8)` was `E0599` here
// ("no method named `cmp` found for u8"), which is the one thing that is not true
// of a program rustc compiles. The method is the operator asked twice, so the last
// line prints the spelling and the operator beside each other — a `cmp` answered
// by a second walk could disagree with `<` and this row would read `true true`.
// ---
fn main() {
    println!("{:?}", 1u8.cmp(&2u8));
    println!("{:?}", 2u8.cmp(&2u8));
    println!("{:?}", 3u8.cmp(&2u8));
    println!("{:?}", (-1i32).cmp(&2i32));
    println!("{:?} {:?}", 5u64.max(9u64), 5u64.min(9u64));
    println!("{} {} {:?}", 1u8 < 2u8, 1u8.cmp(&2u8) == 2u8.cmp(&1u8), "abc".cmp("abd"));
}
