struct P { x: i32 }
impl Drop for P {
    fn drop(&mut self) {}
}
fn main() { println!("{}", 1); }
