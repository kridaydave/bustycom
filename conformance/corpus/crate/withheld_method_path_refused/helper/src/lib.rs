pub struct Buffer {
    digits: i64,
}

impl Buffer {
    pub fn new() -> Buffer {
        Buffer { digits: 7 }
    }

    pub fn digits(&self) -> i64 {
        self.digits
    }

    pub fn format<F: Copy>(&mut self, value: F) -> i64 {
        let _ = value;
        self.digits
    }
}
