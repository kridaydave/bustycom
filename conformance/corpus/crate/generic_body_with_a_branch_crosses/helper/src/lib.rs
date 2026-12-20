pub trait Pick {
    fn flag(&self) -> bool;
    fn yes(&self) -> u64;
    fn no(&self) -> u64;
}

impl Pick for u8 {
    fn flag(&self) -> bool {
        *self == 11u8
    }

    fn yes(&self) -> u64 {
        11
    }

    fn no(&self) -> u64 {
        0
    }
}

pub fn choose<T: Pick>(v: T) -> u64 {
    if v.flag() {
        v.yes()
    } else {
        v.no()
    }
}
