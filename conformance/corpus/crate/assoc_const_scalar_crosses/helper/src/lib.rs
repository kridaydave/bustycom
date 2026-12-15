pub struct Eff(u16);

impl Eff {
    pub const MAX: u32 = 9;
    pub const ON: bool = true;
    const HIDDEN: u32 = 7;
}

pub struct Tag(pub u32);

impl Tag {
    pub const WIDTH: usize = 4;
}
