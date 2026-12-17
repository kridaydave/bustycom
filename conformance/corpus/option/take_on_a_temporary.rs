// kind = "pass"
// stdout = "Some(\"x\")\nSome(\"from a call\")\nNone None\n"
// exit = 0
//
// `take` on a temporary. rustc `&mut`-borrows the statement's own temporary — a
// literal's and a call's answer alike — so the `None` written back lands in a
// slot that is released where the statement ends, and the payload moves out
// before that. A `take` that needed a named place would refuse two programs rustc
// runs, and one that answered the payload without writing `None` anywhere would
// leave the temporary's buffer to be freed twice.
//
// The last line is the empty slot: `None` taken is still `None`, which is the
// `replace(None)` body read at the arm that has nothing to move.
// ---
fn make() -> Option<String> {
    Some(String::from("from a call"))
}

fn main() {
    let taken = Some(String::from("x")).take();
    println!("{:?}", taken);
    let other = make().take();
    println!("{:?}", other);
    let mut empty: Option<i32> = None;
    println!("{:?} {:?}", empty.take(), empty);
}
