// kind = "pass"
// stdout = "9\nabcabcabc\n"
// exit = 0
//
// A `&mut self` receiver on a builtin: the method writes through the borrow into the
// caller's `String`, so the buffer the caller holds is the one that grew. The
// receiver is the `&mut String` a parameter of that shape already is, so the write
// reaches the caller's three words and not a copy of them.
// ---
trait Append {
    fn append_twice(&mut self, text: &str) -> usize;
}

impl Append for String {
    fn append_twice(&mut self, text: &str) -> usize {
        self.push_str(text);
        self.push_str(text);
        self.len()
    }
}

fn main() {
    let mut s = String::from("abc");
    println!("{}", s.append_twice("abc"));
    println!("{}", s);
}
