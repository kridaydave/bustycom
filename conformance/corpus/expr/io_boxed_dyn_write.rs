// kind = "pass"
// stdout = "boxed\nbuffered\ncap 64\nplain\ndone\n"
// exit = 0
// notes = "`Box<dyn Write>` over `stdout().lock()`, `BufWriter` over the lock and over `stdout()`; every byte reaches the descriptor."
// ---
//
// The exact shape a CSV writer takes its sink in: a `Box<dyn Write>` built from the
// standard output's lock. The table's `write` and `write_all` slots are both called
// through the object, and `BufWriter` wraps a lock and a plain `Stdout` both.
use std::io::{self, BufWriter, Write};

fn main() {
    let sink: Box<dyn Write> = Box::new(io::stdout().lock());
    let mut w = sink;
    w.write_all(b"boxed\n").unwrap();
    w.flush().unwrap();

    let mut buffered = BufWriter::with_capacity(64, io::stdout().lock());
    buffered.write_all(b"buffered\n").unwrap();
    buffered.flush().unwrap();
    println!("cap {}", buffered.capacity());

    let mut w2 = io::BufWriter::new(io::stdout());
    w2.write_all(b"plain\n").unwrap();
    w2.flush().unwrap();
    let n = w2.get_ref();
    let _ = n;
    println!("done");
}
