// kind = "pass"
// stdout = "2\nxy\n1 true\n"
// exit = 0
//
// A store through the receiver in a `&mut self` method whose self type is a builtin
// container: a starred `self` assigned a new value replaces the caller's value
// through the borrow, so a `String` gets the new buffer and its length and an
// `Option<i64>` gets the new payload. The receiver is the `&mut String` a
// parameter of that shape already is.
// ---
trait Reset {
    fn reset(&mut self) -> usize;
}

impl Reset for String {
    fn reset(&mut self) -> usize {
        *self = String::from("xy");
        self.len()
    }
}

trait Put {
    fn put(&mut self) -> usize;
}

impl Put for Option<i64> {
    fn put(&mut self) -> usize {
        *self = Some(9);
        1
    }
}

fn main() {
    let mut s = String::from("hello");
    println!("{}", s.reset());
    println!("{}", s);
    let mut o: Option<i64> = Some(1);
    println!("{} {}", o.put(), o.is_some());
}
