pub trait Flags {
    const WIDTH: i64 = 7;

    fn bits(&self) -> u64;
}
