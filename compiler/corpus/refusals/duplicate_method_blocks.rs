struct P { n: i64 }
impl P { fn f(&self) -> i64 { self.n } }
impl P { fn f(&self) -> i64 { self.n + 1 } }
fn main() {
    let p = P { n: 1 };
    println!("{}", p.f());
}
