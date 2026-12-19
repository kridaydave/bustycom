pub struct S(pub u64);

impl core::iter::Extend<u8> for S {
    fn extend<I: IntoIterator<Item = u8>>(&mut self, items: I) {
        for item in items {
            self.0 += item as u64;
        }
    }
}
