pub struct Pair(pub u64);

impl Pair {
    pub fn scale(&self, n: u64) -> u64 {
        self.0 * n
    }
}

pub fn scaled<T: Copy>(pair: &Pair, v: T) -> u64 {
    let _ = v;
    pair.scale(2)
}
