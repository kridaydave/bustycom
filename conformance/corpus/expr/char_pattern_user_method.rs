// kind = "pass"
// stdout = "false true\n"
// exit = 0
//
// A **user** method taking a `char` on a field receiver: ordinary argument
// lowering, which the pattern fix must not touch. The scalar arrives as the `char`
// the signature names and compares as one.
// ---
struct Cursor<'a> {
    rest: &'a str,
}

trait FirstChar {
    fn is_first(&self, ch: char) -> bool;
}

impl FirstChar for &str {
    fn is_first(&self, ch: char) -> bool {
        let mut head = None;
        for c in self.chars() {
            head = Some(c);
            break;
        }
        match head {
            Some(c) => c == ch,
            None => false,
        }
    }
}

impl<'a> Cursor<'a> {
    fn eat(&self, ch: char) -> bool {
        self.rest.is_first(ch)
    }
}

fn main() {
    let cursor = Cursor { rest: "héllo" };
    let e = 'é';
    println!("{} {}", cursor.eat(e), cursor.eat('h'));
}
