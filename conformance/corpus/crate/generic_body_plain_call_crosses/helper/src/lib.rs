pub fn twice(n: u64) -> u64 {
    n + n
}

pub trait Pick {
    fn yes(&self) -> u64;
}

impl Pick for u8 {
    fn yes(&self) -> u64 {
        11
    }
}

pub fn via<T: Pick>(v: T) -> u64 {
    twice(v.yes())
}
