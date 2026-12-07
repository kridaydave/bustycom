struct P { x: i32 }
impl P { const K: i32 = 7; }
fn main() { println!("{}", P::K); }
