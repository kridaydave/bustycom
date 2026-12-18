#[derive(Copy, Clone)]
pub struct Span(usize);

impl Span {
    pub fn call_site() -> Span {
        Span(41)
    }

    pub fn line(&self) -> usize {
        self.0
    }
}

pub struct Owned(usize);

impl Owned {
    pub fn make() -> Owned {
        Owned(7)
    }
}
