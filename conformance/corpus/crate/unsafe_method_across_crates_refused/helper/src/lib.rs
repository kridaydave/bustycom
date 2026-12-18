pub struct Handle(pub u32);

impl Handle {
    pub unsafe fn raw(&self) -> u32 {
        self.0
    }
}
