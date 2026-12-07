struct P { x: i32 }
impl P { fn take(self) -> i32 { self.x } }
fn main() {
    let p = P { x: 1 };
    let r = &p;
    println!("{}", r.take());
}
