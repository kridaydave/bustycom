mod private {
    pub trait Sealed {}
}

pub trait Widget: private::Sealed {
    fn draw(&self) -> i64;
}
