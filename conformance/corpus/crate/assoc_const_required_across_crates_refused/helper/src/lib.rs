pub trait Flags {
    const FLAGS: u64;

    fn bits(&self) -> u64;
}
