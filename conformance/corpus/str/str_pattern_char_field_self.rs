// kind = "pass"
// stdout = "true false false\ntrue false\n"
// exit = 0
//
// The shape proc-macro2 writes: `self.rest.starts_with(ch)` through the `&str`
// **field** of a cursor, from a `&self` method. The receiver's place was never the
// trigger — a local refused too — but this is the program that found the defect, and
// it is the one a real crate compiles.
// ---
struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    fn eat(&self, ch: char) -> bool {
        self.rest.starts_with(ch)
    }

    fn eats(&self, ch: char) -> bool {
        self.rest.ends_with(ch)
    }
}

fn main() {
    let cursor = Cursor { rest: "héllo" };
    let h = 'h';
    let e = 'é';
    let o = 'o';
    println!("{} {} {}", cursor.eat(h), cursor.eat(e), cursor.eat('z'));
    println!("{} {}", cursor.eats(o), cursor.eats(h));
}
