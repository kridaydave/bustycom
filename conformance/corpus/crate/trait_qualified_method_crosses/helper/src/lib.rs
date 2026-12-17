pub trait Simple {
    fn simple(&self) -> usize;
}

impl Simple for str {
    fn simple(&self) -> usize {
        self.len()
    }
}
