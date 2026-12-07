struct P { x: i32 }
impl P { fn at(&self, i: i32) -> i32 { self.x + i } }
fn main() { let p = P { x: 1 }; println!("{}", p.at()); }
