pub trait Thrice {
    fn thrice(&self) -> usize {
        3
    }
}

impl Thrice for str {
    fn thrice(&self) -> usize {
        30
    }
}
