use leaf::X;

pub trait Twice {
    fn twice(&self) -> u8;
    fn plus(&self, other: X) -> u8;
}

impl Twice for X {
    fn twice(&self) -> u8 {
        self.0 * 2
    }

    fn plus(&self, other: X) -> u8 {
        self.0 + other.0
    }
}
