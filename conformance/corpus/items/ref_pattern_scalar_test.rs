// kind = "pass"
// stdout = "two\nmid\ntruth\n"
// exit = 0
//
// A `&` pattern's test compares the *pointee*: `&1` against `&2u8` is false and
// `&2` is true, and a range behind the borrow reads the value it names. Reading
// the receiver instead compared the reference's address against the literal, so
// every one of these arms answered its wildcard — a wrong answer that printed and
// exited cleanly.
// ---
fn main() {
    let a = 2u8;
    let ra = &a;
    match ra { &1 => println!("one"), &2 => println!("two"), _ => println!("other") }
    let b = 5u8;
    let rb = &b;
    match rb { &(1..=3) => println!("low"), &(4..=6) => println!("mid"), _ => println!("high") }
    let t = true;
    let rt = &t;
    match rt { &false => println!("f"), &true => println!("truth") }
}
