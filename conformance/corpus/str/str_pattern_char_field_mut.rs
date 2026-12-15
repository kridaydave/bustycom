// kind = "pass"
// stdout = "true false\n"
// exit = 0
//
// The same field read from a `&mut self` method, where the receiver is a `&mut`
// borrow of the cursor rather than a shared one.
// ---
struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    fn bump(&mut self, ch: char) -> bool {
        self.rest.starts_with(ch)
    }
}

fn main() {
    let mut cursor = Cursor { rest: "-rest" };
    let dash = '-';
    println!("{} {}", cursor.bump(dash), cursor.bump('r'));
}
