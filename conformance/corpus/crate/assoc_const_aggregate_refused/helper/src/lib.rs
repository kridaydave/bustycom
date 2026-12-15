pub struct Eff(u16);

impl Eff {
    pub const BOLD: Self = Self(1 << 0);
}
