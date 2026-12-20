pub struct Pair(pub u64);

impl Pair {
    pub fn keep_it<T>(&self, v: T) -> T {
        v
    }
}

pub fn relay<T: Copy>(pair: &Pair, v: T) -> T {
    pair.keep_it(v)
}
