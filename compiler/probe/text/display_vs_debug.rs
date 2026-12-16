// `Display` and `Debug` are two different faces of one value.
use std::fmt;
struct Celsius(f64);
impl fmt::Display for Celsius {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}C", self.0)
    }
}
impl fmt::Debug for Celsius {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Celsius({})", self.0)
    }
}
fn main() {
    let t = Celsius(21.5);
    println!("{} vs {:?}", t, t);
    let s = String::from("text");
    let v = vec![1, 2];
    println!("{} {:?}", s, s);
    println!("{:?} {}", v, v.len());
    println!("{} {:?} {:?}", 'z', 'z', "z");
    println!("{} {}", true, 1u8);
}
