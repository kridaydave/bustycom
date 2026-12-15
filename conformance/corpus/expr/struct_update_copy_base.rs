// kind = "pass"
// stdout = "1 2 3\n1 2 30\n"
// exit = 0
//
// A struct whose fields are all `Copy` is copied out of, not moved out of, so the
// base binding is still readable after the update — rustc's rule, and the one a
// move here would break.
// ---
struct P {
    x: i32,
    y: i32,
    z: i32,
}

fn main() {
    let a = P { x: 1, y: 2, z: 3 };
    let b = P { z: 30, ..a };
    println!("{} {} {}", a.x, a.y, a.z);
    println!("{} {} {}", b.x, b.y, b.z);
}
