pub trait Twice {
    fn twice(&self) -> usize {
        2
    }
}

impl Twice for str {}
