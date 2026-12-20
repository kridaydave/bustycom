pub trait Pick {
    fn flag(&self) -> bool;
    fn no(&self) -> u64;
}

impl Pick for u8 {
    fn flag(&self) -> bool {
        *self == 11u8
    }

    fn no(&self) -> u64 {
        0
    }
}

pub fn magnitude<T: Pick>(v: T) -> u64 {
    if v.flag() {
        panic!("negative input");
    } else {
        v.no()
    }
}
