pub struct Held {
    pub n: u32,
}

pub fn held_id() -> core::any::TypeId {
    core::any::TypeId::of::<Held>()
}
