// kind = "pass"
// stdout = "3\n1\n"
// exit = 0
//
// A closure that calls a `&mut self` method on a value it captured: the receiver
// is the capture, borrowed for the call, and the capture is not moved by the
// receiver read. The closure is `FnMut`, as `for_each` requires.
// ---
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

fn main() {
    let mut sink = Sink::new();
    let xs = vec![1u32, 2, 3];
    xs.into_iter().for_each(|x| sink.add(x));
    println!("{}", sink.len());
    let mut one = Sink::new();
    let mut f = || one.add(9);
    f();
    println!("{}", one.len());
}
