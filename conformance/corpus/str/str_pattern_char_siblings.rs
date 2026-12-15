// kind = "pass"
// stdout = "true Some(6) [uro,7] [\u20acuro,]\n2 1 [none]\ntrue Some(5) [ab]\n"
// exit = 0
//
// Every `str` method this build takes a `char` pattern for, each on a **field**
// receiver and each with the scalar in a variable: `contains`, `find`,
// `strip_prefix`, `strip_suffix` and `split`. A pattern wider than one byte is the
// half a byte comparison would get wrong — `strip_prefix('€')` cuts three bytes and
// `strip_suffix('7')` one — and the four-byte scalar is the widest encoding the slot
// holds.
// ---
struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    fn has(&self, ch: char) -> bool {
        self.rest.contains(ch)
    }
    fn at(&self, ch: char) -> Option<usize> {
        self.rest.find(ch)
    }
    fn after(&self, ch: char) -> &'a str {
        match self.rest.strip_prefix(ch) {
            Some(rest) => rest,
            None => "none",
        }
    }
    fn before(&self, ch: char) -> &'a str {
        match self.rest.strip_suffix(ch) {
            Some(rest) => rest,
            None => "none",
        }
    }
    fn pieces(&self, ch: char) -> usize {
        let mut count = 0;
        for piece in self.rest.split(ch) {
            if !piece.is_empty() {
                count += 1;
            }
        }
        count
    }
}

fn main() {
    let cursor = Cursor { rest: "€uro,7" };
    let euro = '€';
    println!("{} {:?} [{}] [{}]", cursor.has(euro), cursor.at(','), cursor.after(euro), cursor.before('7'));
    println!("{} {} [{}]", cursor.pieces(','), cursor.pieces(euro), cursor.after('x'));
    let wide = Cursor { rest: "😀ab" };
    let smile = '😀';
    println!("{} {:?} [{}]", wide.has(smile), wide.at('b'), wide.after(smile));
}
