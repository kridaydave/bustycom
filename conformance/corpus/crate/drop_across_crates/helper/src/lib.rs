use std::sync::atomic::{AtomicUsize, Ordering};

static RELEASED: AtomicUsize = AtomicUsize::new(0);

pub fn released() -> usize {
    RELEASED.load(Ordering::SeqCst)
}

pub struct Gauge(pub u8);

impl Gauge {
    pub fn reading(&self) -> u8 {
        self.0
    }
}

impl Drop for Gauge {
    fn drop(&mut self) {
        RELEASED.fetch_add(1, Ordering::SeqCst);
    }
}
