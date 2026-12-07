struct P { x: i32 }
fn make() -> P { P { x: 1 } }
fn main() { let r = &make(); println!("{}", r.x); }
