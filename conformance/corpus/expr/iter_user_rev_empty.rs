// kind = "pass"
// stdout = "turns 0\ndone\n"
// exit = 0
//
// A `Rev` over an iterator whose `next_back` answers `None` at once: the body never
// runs and the counter it would have stepped says so.
// ---
struct Empty;

impl Iterator for Empty {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        None
    }
}

impl DoubleEndedIterator for Empty {
    fn next_back(&mut self) -> Option<u8> {
        None
    }
}

fn main() {
    let mut turns = 0;
    for v in Empty.rev() {
        turns = turns + 1;
        println!("{}", v);
    }
    println!("turns {}", turns);
    println!("done");
}
