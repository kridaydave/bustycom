// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// A module file's children live in a directory named after its stem: `shapes.rs`
// declaring `mod point;` reads `shapes/point.rs`, not `point.rs` beside it. The rig's
// reachability scan and the compiler have to agree on that directory or one of them
// reads a file the other never did.
// ---
mod shapes;

fn main() {
    println!("{}", shapes::point::Point::new(6).x);
}
