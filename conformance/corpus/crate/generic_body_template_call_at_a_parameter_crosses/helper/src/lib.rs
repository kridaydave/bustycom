pub fn identity<T>(v: T) -> T {
    v
}

pub fn relay<T>(v: T) -> T {
    identity(v)
}
