pub trait Pick {
    fn yes(&self) -> u64;
    fn no(&self) -> u64;
}

impl Pick for u8 {
    fn yes(&self) -> u64 {
        11
    }

    fn no(&self) -> u64 {
        0
    }
}

pub fn above<T: Pick>(n: i64, v: T) -> u64 {
    if n > 5 {
        v.yes()
    } else {
        v.no()
    }
}

pub fn larger<T: Pick>(a: i64, b: i64, v: T) -> u64 {
    if a > b {
        v.yes()
    } else {
        v.no()
    }
}
