enum E1 { A, C }
enum E2 { A }
fn main() {
    let e = E1::A;
    match e {
        E2::A => println!("wrong arm"),
        E1::C => println!("c"),
        E1::A => println!("right arm"),
    }
}
