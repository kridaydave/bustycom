pub struct Mixer {
    pub base: u32,
}

impl Mixer {
    pub fn blended(&self, other: u32) -> u32 {
        self.base * 2 + other
    }
}

pub fn seven() -> u32 {
    7
}
