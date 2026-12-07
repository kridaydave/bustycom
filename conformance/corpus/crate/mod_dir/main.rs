// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// The 2018 layout with `mod.rs`: `shapes/mod.rs` declares `point`, and `point.rs` sits
// inside `shapes/`. A resolver that only looked for `shapes.rs` would refuse this.
// ---
mod shapes;

fn main() {
    let p = shapes::point::Point::new(2);
    println!("{}", shapes::point::twice(&p));
}
