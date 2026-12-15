// A compound assignment through a call index: `slots[index_of()] += 10` reads
// the place once, as rustc does. This file took the question the refusal row of
// the same name was declining, and it counts the call: a desugaring into
// `slots[i] = slots[i] + 10` would print `2` where rustc prints `1`.
fn index_of(calls: &mut i32) -> usize {
    *calls += 1;
    1
}

fn main() {
    let mut calls = 0;
    let mut slots = [1u64, 2, 3];
    slots[index_of(&mut calls)] += 10;
    slots[index_of(&mut calls)] |= 1;
    println!("{} {} {}", slots[1], slots[0], calls);
}
