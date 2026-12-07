enum E { A, B(i64) }
fn main() {
    let e = E::B(1);
    match e {
        E::B(x, y) => println!("{} {}", x, y),
        E::A => println!("a"),
    }
}
