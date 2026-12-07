struct P { x: i32 }
impl P {
    fn f(&self) -> i32 { 1 }
    fn f(&self) -> i32 { 2 }
}
fn main() { let p = P { x: 1 }; println!("{}", p.f()); }
