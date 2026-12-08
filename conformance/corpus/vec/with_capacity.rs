// kind = "pass"
// stdout = "0 5\n1 5\n5 5\n6 10\n"
// exit = 0
//
// `with_capacity` is the capacity written, not a rounded guess: five elements of
// room and nothing live. Filling it exactly does not move the buffer, and the push
// after that doubles it.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::with_capacity(5);
    println!("{} {}", v.len(), v.capacity());
    v.push(1);
    println!("{} {}", v.len(), v.capacity());
    v.push(2);
    v.push(3);
    v.push(4);
    v.push(5);
    println!("{} {}", v.len(), v.capacity());
    v.push(6);
    println!("{} {}", v.len(), v.capacity());
}
