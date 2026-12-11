// kind = "pass"
// stdout = "27\n12\n1\n"
// exit = 0
// ---
trait Shape {
    fn area(&self) -> f64;
}
struct Circ {
    r: f64,
}
impl Shape for Circ {
    fn area(&self) -> f64 {
        3.0 * self.r * self.r
    }
}
fn show(s: &dyn Shape) -> f64 {
    s.area()
}
fn main() {
    let s: &dyn Shape = &Circ { r: 3.0 };
    println!("{}", s.area());
    println!("{}", show(&Circ { r: 2.0 }));
    let a = &Circ { r: 1.0 };
    println!("{}", a.r);
}
