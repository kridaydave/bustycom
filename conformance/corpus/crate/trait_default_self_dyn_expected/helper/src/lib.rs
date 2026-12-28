pub trait Expected {
    fn show(&self) -> u8;
}

pub trait Error: Sized {
    fn invalid(v: &str, exp: &dyn Expected) -> Self;
}

pub trait Visitor: Sized {
    fn expecting(&self) -> u8;
    fn visit_str<E: Error>(self, v: &str) -> Result<u8, E> {
        Err(Error::invalid(v, &self))
    }
}

impl<T: Visitor> Expected for T {
    fn show(&self) -> u8 {
        self.expecting()
    }
}
