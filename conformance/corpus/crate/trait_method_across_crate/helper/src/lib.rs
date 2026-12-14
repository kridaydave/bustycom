pub trait Doubling {
    fn doubled(&self) -> u32;
}

impl Doubling for u32 {
    fn doubled(&self) -> u32 {
        *self * 2
    }
}
