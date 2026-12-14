// kind = "pass"
// stdout = "7:text: boom\n3:code 42\na text error\na code error\n"
// exit = 0
//
// anyhow's own field shape: a `Box<dyn StdError + Send + Sync>` held by a struct
// and reached through it. `Payload` is passed to a function by reference, so the
// object is read where the caller cannot name it, and two concrete errors are
// stored so each call reads its *own* object's table: a build that settled one
// table for the whole `dyn Error` row prints `code 42` twice.
//
// The bounds beside the object trait are the shape rustc writes for an error
// payload (`+ Send + Sync`), and the field sits beside a scalar so a build that
// treated the object as one word would misplace `tag`. `description` is called
// through the field as well as `{}`, so the table's own slot and its Display
// supertrait's are both reached from a field.
// ---
use std::error::Error;
use std::fmt;

#[derive(Debug)]
struct Text {
    text: String,
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "text: {}", self.text)
    }
}

impl Error for Text {
    fn description(&self) -> &str {
        "a text error"
    }
}

#[derive(Debug)]
struct Code {
    code: i64,
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "code {}", self.code)
    }
}

impl Error for Code {
    fn description(&self) -> &str {
        "a code error"
    }
}

struct Payload {
    tag: i64,
    inner: Box<dyn Error + Send + Sync>,
}

fn render(p: &Payload) -> String {
    format!("{}:{}", p.tag, p.inner)
}

fn main() {
    let a = Payload { tag: 7, inner: Box::new(Text { text: "boom".to_string() }) };
    let b = Payload { tag: 3, inner: Box::new(Code { code: 42 }) };
    println!("{}", render(&a));
    println!("{}", render(&b));
    println!("{}", a.inner.description());
    println!("{}", b.inner.description());
}
