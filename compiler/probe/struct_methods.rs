// An inherent impl with a constructor, a chain, a field borrow and a summed field.
struct Holder {
    name: String,
    counts: Vec<i32>,
}

impl Holder {
    fn new(name: &str) -> Holder {
        Holder { name: name.to_string(), counts: Vec::new() }
    }
    fn add(&mut self, n: i32) -> &mut Holder {
        self.counts.push(n);
        self
    }
    fn total(&self) -> i32 {
        self.counts.iter().sum()
    }
}

struct Inner {
    value: i32,
}

struct Outer {
    inner: Inner,
    label: char,
}

impl Outer {
    fn double(&self) -> i32 {
        self.inner.value * 2
    }
}

fn main() {
    let mut h = Holder::new("x");
    h.add(1).add(2).add(3);
    println!("{} {} {}", h.name, h.counts.len(), h.total());
    let o = Outer { inner: Inner { value: 21 }, label: 'z' };
    println!("{} {} {}", o.double(), o.inner.value, o.label);
    let borrowed = &o.inner;
    println!("{}", borrowed.value);
}
