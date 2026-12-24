// A closure calling a `&mut self` method on its capture, and `flatten` over an
// item whose own `IntoIterator` impl walks a sequence: the two `quote 1.0.47`
// shapes inside proc-macro2's `Extend` impls.
struct Sink {
    items: Vec<u32>,
}

impl Sink {
    fn new() -> Sink {
        Sink { items: Vec::new() }
    }

    fn add(&mut self, x: u32) {
        self.items.push(x);
    }

    fn len(&self) -> usize {
        self.items.len()
    }
}

struct Stream {
    inner: Vec<u32>,
}

impl IntoIterator for Stream {
    type Item = u32;
    type IntoIter = std::vec::IntoIter<u32>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

fn main() {
    let mut sink = Sink::new();
    let xs = vec![1u32, 2, 3];
    xs.into_iter().for_each(|x| sink.add(x));
    let streams = vec![Stream { inner: vec![4u32, 5] }, Stream { inner: vec![6u32] }];
    let sum: u32 = streams.into_iter().flatten().sum();
    println!("{} {}", sink.len(), sum);
}
