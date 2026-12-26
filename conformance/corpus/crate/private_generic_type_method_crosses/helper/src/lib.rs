mod private {
    pub struct Held<T> { pub n: u64, pub tag: [T; 0] }

    impl<T> Held<T> {
        pub fn read(&self) -> u64 { self.n }
        pub fn bump(&mut self, k: u64) { self.n = k; }
    }
}

pub struct Outer { inner: private::Held<u64> }

impl Outer {
    pub fn new(n: u64) -> Outer { Outer { inner: private::Held { n, tag: [] } } }

    pub fn add<I>(&mut self, _it: I) -> u64 {
        self.inner.bump(100);
        self.inner.read()
    }
}
