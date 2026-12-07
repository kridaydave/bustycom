struct P { n: i64 }
fn main() {
    let a = P { n: 1 };
    let mut i = 0;
    while i < 10 {
        i = i + 1;
        let b = a;
        println!("{}", b.n);
    }
}
