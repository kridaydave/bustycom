pub trait Joined {
    fn joined(a: u32, b: u32) -> u32;
}

impl Joined for u8 {
    fn joined(a: u32, b: u32) -> u32 {
        a + b
    }
}
