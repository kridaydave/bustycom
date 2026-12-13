use core::ops::Add;

trait Total: Copy + Add<Output = Self> {}

impl Total for u32 {}

fn twice<T: Total>(a: T, b: T) -> T {
    a + b
}

fn main() {
    println!("{} {}", twice(20u32, 22u32), twice(3u32, 3u32));
}
