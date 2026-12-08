// `dyn Trait` written by value: a trait object is unsized, so there is no storage
// for a parameter or a local of that type. It is nameable only behind `&`, `&mut`
// or `Box`, which is the same rule rustc's E0277 states.
trait Shape {
    fn area(&self) -> i64;
}

fn measure(s: dyn Shape) -> i64 {
    s.area()
}

fn main() {
    println!("{}", 1);
}
