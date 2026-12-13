// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n0 1 2 \n"
// exit = 0
//
// `std::collections::LinkedList` is not built, and the ordering question is the
// same one `VecDeque` asks: front to back is defined, so a model that matches
// this case is honest whatever it is made of.
// ---
use std::collections::LinkedList;

fn main() {
    let mut l = LinkedList::new();
    l.push_back(1);
    l.push_back(2);
    l.push_front(0);
    println!("{}", l.len());
    for v in &l {
        print!("{v} ");
    }
    println!();
}
