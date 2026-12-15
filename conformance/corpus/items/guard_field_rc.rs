// kind = "pass"
// stdout = "3 4\n3\n"
// exit = 0
//
// `Rc`'s field projection: `rc.x` is `(*rc).x`. `Rc` declares no `Deref` of its own
// in this build's floor, so the field is the smart pointer's word read at the
// pointee's offset rather than a call to an impl that is not there — the same walk
// `Arc` takes. `Rc::clone` after the reads proves the handle still owns its block.
// ---
use std::rc::Rc;

struct Point {
    x: i32,
    y: i32,
}

fn main() {
    let rc = Rc::new(Point { x: 3, y: 4 });
    println!("{} {}", rc.x, rc.y);
    let second = Rc::clone(&rc);
    println!("{}", second.x);
}
