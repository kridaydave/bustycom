enum E { A, B }
fn main() {
    let e = E::B;
    match e {
        A => println!("branch A"),
        _ => println!("wild"),
    }
}
