struct I { n: i32 }
impl I { fn bump(&mut self) { self.n = self.n + 1; } }
fn main() {
    let i = I { n: 1 };
    let r = &i;
    r.n = 2;
    println!("{}", r.n);
}
