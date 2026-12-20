pub fn pick_pair<T: Copy>(flag: bool, a: T, b: T) -> T {
    let x = a;
    let y = b;
    if flag {
        return x;
    }
    y
}
