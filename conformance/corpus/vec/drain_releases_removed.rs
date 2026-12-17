// kind = "pass"
// stdout = "held 3\ndrop a 1\ndrop b 2\ndrop c 3\nleft 0 cap true\nend\n"
// exit = 0
//
// The elements a `drain(..)` takes are the answer's, not the receiver's: dropped
// with the answer, once each, in the order they were taken. A release that ran
// twice would print a line twice or abort, and one that never ran would print
// nothing; the receiver afterwards is empty and still holds its buffer.
// ---
struct D {
    name: String,
    n: i64,
}
impl Drop for D {
    fn drop(&mut self) {
        println!("drop {} {}", self.name.as_str(), self.n);
    }
}

fn make(tag: &str, n: i64) -> D {
    D { name: String::from(tag), n }
}

fn main() {
    let mut w: Vec<D> = Vec::new();
    w.push(make("a", 1));
    w.push(make("b", 2));
    w.push(make("c", 3));
    {
        let held = w.drain(..);
        println!("held {}", held.len());
    }
    println!("left {} cap {}", w.len(), w.capacity() > 0);
    println!("end");
}
