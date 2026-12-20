pub fn early<T: Copy>(flag: bool, a: T, b: T) -> T {
    if flag {
        return a;
    }
    b
}
