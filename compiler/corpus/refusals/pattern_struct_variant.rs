enum E { V { x: i64 } }
fn main() {
    let e = E::V { x: 1 };
    match e {
        E::V => println!("v"),
    }
}
