pub trait Shape {
    fn ten(&self) -> u32;
    fn twenty(&self) -> u32;
    fn thirty(&self) -> u32;
    fn only_sized(&self) -> u32
    where
        Self: Sized,
    {
        999
    }
}

pub trait Expected {
    fn weight(&self) -> u32;
}

impl std::fmt::Display for dyn Expected + '_ {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "expected {}", self.weight())
    }
}
