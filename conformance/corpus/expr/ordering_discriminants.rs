// kind = "pass"
// stdout = "-1 0 1\n-1 0 1\n-1 -1 0\n255 1\n-1 -1\n-1 1\n-1 1\n1 -1\nless\ntrue true\nLess Greater\n[1, 2, 3]\n"
// exit = 0
//
// `core::cmp::Ordering`'s discriminants as a program reads them: `Less` is -1,
// `Equal` 0 and `Greater` 1, which is what rustc declares under `#[repr(i8)]`
// and what a cast of a `cmp` answer observes. They were the variants' positions
// instead — 0, 1, 2 — so `(1i32).cmp(&2) as i32` printed `0` where rustc prints
// `-1`. A refusal would have failed a case by name; this was a wrong value that
// every lane we run counts as a pass, because nothing compared the bytes.
//
// The rest of the file is the neighbours that must not move with it: the three
// questions a `match` asks, the operators and predicates that compare an
// `Ordering` by equality and by `<`, `Debug`, and the comparison methods of a
// number, a byte string, a float, a derived `Ord` and `Reverse` (whose whole
// meaning is that its order is the opposite one).
//
// Expected text was taken from rustc 1.100.1 running this same program.
// ---
use std::cmp::{Ordering, Reverse};

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct S(u8);

fn main() {
    println!("{} {} {}", Ordering::Less as i32, Ordering::Equal as i32, Ordering::Greater as i32);
    println!("{} {} {}", (1i32).cmp(&2) as i32, (1i32).cmp(&1) as i32, (2i32).cmp(&1) as i32);
    println!("{} {} {}", (1u8).cmp(&2u8) as i8, (1i128).cmp(&2) as i8, (1i64).cmp(&1) as i8);
    println!("{} {}", (1i32).cmp(&2) as u8, (2i32).cmp(&1) as u8);
    println!("{} {}", "a".cmp("b") as i32, "abc".cmp("abd") as i32);
    println!("{} {}", (1.5f64).partial_cmp(&2.5).unwrap() as i32, (2.5f64).partial_cmp(&1.5).unwrap() as i32);
    println!("{} {}", S(1).cmp(&S(2)) as i32, S(2).cmp(&S(1)) as i32);
    println!("{} {}", Reverse(1).cmp(&Reverse(2)) as i32, Reverse(2).cmp(&Reverse(1)) as i32);
    match (1i32).cmp(&2) {
        Ordering::Less => println!("less"),
        Ordering::Equal => println!("equal"),
        Ordering::Greater => println!("greater"),
    }
    println!("{} {}", (1i32).cmp(&2) == Ordering::Less, (1i32).cmp(&2) < Ordering::Equal);
    println!("{:?} {:?}", (1i32).cmp(&2), (2i32).cmp(&1));
    let mut v = vec![3i32, 1, 2];
    v.sort();
    println!("{:?}", v);
}
