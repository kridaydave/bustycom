// kind = "pass"
// stdout = "len 4 | 1 2 3 4 |\n1 4\nlen 4 | 2 3 5 6 |\nlen 5 | 0 2 3 5 6 |\nlen 6 | -1 0 2 3 5 6 |\nlen 1 | 9 |\n9 \n0 true\nfalse\ntrue\n"
// exit = 0
//
// `std::collections::VecDeque`: a ring, and its order is its definition. The
// queue is built at capacity 4 and pushed six times, so the second batch has to
// wrap; a `push_front` then lands before everything the ring already held, and
// `reserve` past the capacity has to keep both ends in order across the growth.
// `clear` and its reuse, a drain by `pop_front`, and an empty deque that is both
// popped and looped over pin the answers rustc gives at the edges.
// ---
use std::collections::VecDeque;

fn dump(d: &VecDeque<i32>) {
    print!("len {} |", d.len());
    for v in d.iter() {
        print!(" {v}");
    }
    println!(" |");
}

fn main() {
    let mut d: VecDeque<i32> = VecDeque::with_capacity(4);
    for v in 1..=4 {
        d.push_back(v);
    }
    dump(&d);
    println!("{} {}", d.pop_front().unwrap(), d.pop_back().unwrap());
    d.push_back(5);
    d.push_back(6);
    dump(&d);
    d.push_front(0);
    dump(&d);
    d.reserve(8);
    d.push_front(-1);
    dump(&d);
    d.clear();
    d.push_back(9);
    dump(&d);
    while let Some(v) = d.pop_front() {
        print!("{v} ");
    }
    println!("");
    println!("{} {}", d.len(), d.is_empty());
    let mut empty: VecDeque<i32> = VecDeque::new();
    println!("{}", empty.pop_back().is_some());
    for v in &empty {
        print!("never {v}");
    }
    println!("{}", empty.is_empty());
}
