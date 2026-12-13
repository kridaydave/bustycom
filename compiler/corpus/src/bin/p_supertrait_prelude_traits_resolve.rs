use core::ops::Add;

trait Total: Copy + From<u8> + PartialOrd + Add<Output = Self> {}

fn main() {
    println!("declared");
}
