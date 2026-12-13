// kind = "refuse"
// code = "BUSTY002"
// stdout = "4\n"
// exit = 0
//
// `VecDeque::capacity` is not built: this build's ring has a capacity of its own
// choosing, and rustc's is a promise about amortised growth (`reserve` may take
// more than asked). The method is refused **by name** rather than answered with a
// number the ring cannot promise, which is the rule every unimplemented method
// here follows.
// ---
use std::collections::VecDeque;

fn main() {
    let mut d: VecDeque<i32> = VecDeque::with_capacity(4);
    d.push_back(1);
    println!("{}", d.capacity());
}
