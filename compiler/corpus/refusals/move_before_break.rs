struct P { n: i64 }
fn main() {
    let a = P { n: 1 };
    loop {
        let b = a;
        break;
    }
    println!("{}", a.n);
}
