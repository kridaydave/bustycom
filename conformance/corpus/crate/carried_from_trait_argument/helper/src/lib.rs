pub struct Bag(pub u64);

impl Bag {
    pub fn new(iter: impl IntoIterator<Item = u64>) -> Self {
        let iter = iter.into_iter();
        Self::from(iter)
    }
}

impl<I> From<I> for Bag
where
    I: Iterator<Item = u64>,
{
    fn from(val: I) -> Self {
        let mut total = 0u64;
        for x in val {
            total += x;
        }
        Self(total)
    }
}
