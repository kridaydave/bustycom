pub fn literal<T: Copy>(v: T) -> u64 {
    let _ = v;
    7
}

pub fn early_literal<T: Copy>(flag: bool, v: T) -> u64 {
    let _ = v;
    if flag {
        return 1;
    }
    2
}
