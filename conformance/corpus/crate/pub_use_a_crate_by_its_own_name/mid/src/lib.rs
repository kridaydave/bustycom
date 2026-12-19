pub mod __private {
    pub use quote;
}

pub fn through_export() -> u8 {
    __private::quote::nested::eleven() + 1
}
