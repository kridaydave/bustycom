// `mem::swap`, `mem::replace` and `Option::take` move values without moving the binding.
use std::mem;
fn main() {
    let mut a = String::from("left");
    let mut b = String::from("right");
    mem::swap(&mut a, &mut b);
    println!("{} {}", a, b);
    let old = mem::replace(&mut a, String::from("new"));
    println!("{} {}", old, a);
    let mut slot = Some(String::from("held"));
    let taken = slot.take();
    println!("{:?} {:?}", taken, slot);
}
