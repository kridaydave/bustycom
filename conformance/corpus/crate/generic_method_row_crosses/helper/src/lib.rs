pub struct Tag(pub u64);

impl Tag {
    /// The non-generic neighbour: it crossed before this row existed and must keep
    /// crossing, so a change that broke the ordinary path would fail here rather
    /// than silently pass on the new one.
    pub fn bump(&mut self, by: u64) {
        self.0 += by;
    }

    pub fn keep<T>(&self, value: T) -> T {
        value
    }
}

pub trait Tagged {
    fn tagged<T>(&self, value: T) -> T;
    fn plain(&self) -> u64;
}

impl Tagged for Tag {
    fn tagged<T>(&self, value: T) -> T {
        value
    }

    fn plain(&self) -> u64 {
        self.0
    }
}
