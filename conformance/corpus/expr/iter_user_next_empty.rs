// kind = "pass"
// stdout = "turns 0\n"
// exit = 0
//
// An iterator whose `next` answers `None` at once: the loop's body never runs, and
// the counter the body would have stepped says so. A `for` over a user iterator that
// ran its body once for the empty case would print `turns 1`.
// ---
struct Empty;

impl Iterator for Empty {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        None
    }
}

fn main() {
    let mut turns = 0;
    for v in Empty {
        turns = turns + 1;
        println!("{}", v);
    }
    println!("turns {}", turns);
}
