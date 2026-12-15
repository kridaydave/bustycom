pub trait Sizing {
    const N: usize;

    fn twice(&self) -> usize {
        Self::N * 2
    }
}

pub struct Tag(pub u32);

impl Sizing for Tag {
    const N: usize = 11;
}
