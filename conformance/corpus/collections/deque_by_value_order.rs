// kind = "pass"
// stdout = "5 6 7 8 9 10 11 100 101 102 103 104 105 106 sum 777\n5\n"
// exit = 0
//
// `for x in deque` — rustc's `IntoIterator for VecDeque<T>`, front to back with
// each element moved out of the ring. The ring is wrapped on purpose: twelve
// pushes then five pops leave the live elements straddling the end of the
// buffer, so a walk of the storage would print them in the wrong order and a walk
// of the logical index prints rustc's. The second loop breaks after one element,
// which is the turn the ring's remaining elements are still the ring's to free.
//
// An element in a `VecDeque` owns nothing (the checker admits only bytes), so
// "moved out" here is a copy of the element and the ring goes back exactly once.
// ---
use std::collections::VecDeque;

fn main() {
    let mut d: VecDeque<i64> = VecDeque::new();
    for i in 0..12 {
        d.push_back(i);
    }
    for _ in 0..5 {
        d.pop_front();
    }
    for i in 0..7 {
        d.push_back(100 + i);
    }
    let mut sum = 0;
    for x in d {
        sum += x;
        print!("{} ", x);
    }
    println!("sum {}", sum);

    let mut e: VecDeque<i32> = VecDeque::new();
    e.push_back(5);
    e.push_back(6);
    e.push_back(7);
    for x in e {
        println!("{}", x);
        break;
    }
}
