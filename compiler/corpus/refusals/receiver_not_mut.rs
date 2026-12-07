struct P { x: i32 }
impl P { fn bump(&mut self) { self.x = self.x + 1; } }
fn main() {
    let p = P { x: 1 };
    p.bump();
    println!("{}", p.x);
}
